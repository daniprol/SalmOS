//! Takes a letter apart. Whoever wrote it may have wanted to break this, so nothing here fails or panics:
//! what can't be read is left out.

use jiff::tz::TimeZone;
use mail_parser::{Message, MessagePart, PartKind};
use os_core::mail::{Invite, Letter, LetterPart, MailHint};
use os_core::{MailFile, OsError, tr};

use super::clean::{clean, clean_address, clean_line, cut};
use super::dom::Dom;
use super::flow::{all_text, find_links};
use super::plain::{self, Wrap};
use super::{body, hints, html, invite, original, quotes, sender, subjects};

/// How much of the text is in a list.
const START: usize = 200;

/// What the engine keeps of a letter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadLetter {
    /// Without the angle brackets. Empty when the letter has none.
    pub message_id: String,
    /// The letters that it follows, from `References` and `In-Reply-To`, the oldest first.
    pub references: Vec<String>,
    /// Without `id`, `thread`, `account`, `unread` and `starred`, which the engine knows.
    pub letter: Letter,
    /// All words, for the search. Without older letters that it quotes.
    pub text: String,
    /// The start of the text in one line, for a list.
    pub start: String,
    /// What the fixed rules see. A letter in it has the id 0.
    pub hint: Option<MailHint>,
    /// It went to many people: a newsletter, or something that a machine sends.
    pub is_bulk: bool,
    /// A machine wrote it on its own, such as that somebody is on holiday.
    pub is_automatic: bool,
    /// The address for unsubscribing with one request (RFC 8058).
    pub unsubscribe_now: Option<String>,
    /// What a letter for unsubscribing has to be about, because some lists only know it by that.
    pub unsubscribe_subject: String,
}

/// Reads a whole letter, or only its header lines.
pub fn read_letter(raw: &[u8]) -> ReadLetter {
    let Some(message) = body::parse(raw) else { return ReadLetter::default() };
    let headers = message.headers();
    let from = sender::people(message.from()).into_iter().next();
    let from = from.or_else(|| sender::people(message.sender()).into_iter().next());
    let from = from.unwrap_or_default();
    let reply_to = sender::people(message.reply_to());
    let leaving = sender::unsubscribe(&headers);
    let subject = clean_line(message.subject().unwrap_or_default());
    let is_forward = subjects::is_forward(&subject);

    let pages = body::pages(&message);
    let text = read_text(&message, pages.as_deref(), is_forward);
    let letter = Letter {
        warnings: sender::warnings(&message, &from, &reply_to),
        to: message.all_to().flat_map(|it| sender::people(Some(it))).collect(),
        cc: message.all_cc().flat_map(|it| sender::people(Some(it))).collect(),
        from,
        reply_to,
        subject,
        at_ms: written_at(&message),
        files: body::files(&message, &text.shown).iter().map(body::describe).collect(),
        invite: read_invite(&message),
        unsubscribe: leaving.how,
        has_original: pages.is_some(),
        outside_pictures: text.outside,
        parts: text.parts,
        ..Letter::default()
    };
    let own = clean(&all_text(&letter.parts, false));
    let any = if own.is_empty() { all_text(&letter.parts, true) } else { own.clone() };
    ReadLetter {
        message_id: clean_address(message.message_id().unwrap_or_default()),
        references: sender::references(&headers),
        start: cut(&clean_line(cut(&any, START * 4)), START).trim_end().into(),
        hint: hints::find(&letter, &own),
        is_bulk: sender::is_bulk(&headers, &letter.from),
        is_automatic: sender::is_automatic(&headers, &letter.from),
        unsubscribe_now: leaving.now,
        unsubscribe_subject: leaving.subject,
        text: own,
        letter,
    }
}

#[derive(Default)]
struct Text {
    parts: Vec<LetterPart>,
    /// The ids of the pictures in it.
    shown: std::collections::HashSet<String>,
    outside: usize,
}

fn read_text(message: &Message, pages: Option<&[MessagePart]>, is_forward: bool) -> Text {
    let mut text = Text::default();
    let mut doms = Vec::new();
    for part in pages.unwrap_or_default() {
        let content = part.text().unwrap_or_default();
        if matches!(part.kind(), PartKind::Html) {
            let dom = Dom::read(&content);
            text.parts.extend(html::parts(&dom));
            doms.push(dom);
        } else {
            text.parts.extend(plain::parts(&content, wrap(part)));
        }
    }
    let written = original::look_at(&doms);
    (text.shown, text.outside) = (written.shown, written.outside.len());
    if text.parts.is_empty() {
        for part in body::texts(message) {
            let content = part.text().unwrap_or_default();
            // A page is only here when the letter has no other text, and then it was read already.
            if !matches!(part.kind(), PartKind::Html) {
                text.parts.extend(plain::parts(&content, wrap(&part)));
            }
        }
    }
    text.parts = quotes::arrange(std::mem::take(&mut text.parts), is_forward);
    find_links(&mut text.parts);
    text
}

fn wrap(part: &MessagePart) -> Wrap {
    let is = |name: &str, value: &str| {
        let known = part.content_type().and_then(|it| it.attribute(name));
        known.is_some_and(|it| it.eq_ignore_ascii_case(value))
    };
    if is("format", "flowed") { Wrap::Flowed { delete: is("delsp", "yes") } } else { Wrap::Fixed }
}

/// When it was written, or at least when it came.
fn written_at(message: &Message) -> u64 {
    let received = message.all_received().next().and_then(|it| it.date());
    let date = message.date().filter(|it| it.is_valid()).or(received.filter(|it| it.is_valid()));
    date.map_or(0, |it| u64::try_from(it.to_timestamp()).unwrap_or(0) * 1000)
}

fn read_invite(message: &Message) -> Option<Invite> {
    let here = TimeZone::system();
    calendars(message).iter().find_map(|(file, method)| invite::read_invite(file, method, &here))
}

/// The calendar files of a letter, and what the letter says that they are for.
pub fn calendars(message: &Message) -> Vec<(String, String)> {
    let read = |part: MessagePart| {
        let method = part.content_type().and_then(|it| it.attribute("method")).unwrap_or_default();
        let bytes = part.decoded();
        let text = part.text().map_or_else(|| String::from_utf8_lossy(&bytes).into(), String::from);
        (text, method.to_string())
    };
    body::calendars(message).into_iter().map(read).collect()
}

/// The file at this position of [`Letter::files`].
pub fn read_file(raw: &[u8], file: usize) -> Result<MailFile, OsError> {
    let gone = || OsError::Web(tr("This file is not in the letter").into());
    all_files(raw).into_iter().nth(file).ok_or_else(gone)
}

/// All attachments, in the order of [`Letter::files`].
pub fn all_files(raw: &[u8]) -> Vec<MailFile> {
    let Some(message) = body::parse(raw) else { return Vec::new() };
    let pages = body::pages(&message).unwrap_or_default();
    let pages = pages.iter().filter(|it| matches!(it.kind(), PartKind::Html));
    let doms: Vec<Dom> = pages.map(|it| Dom::read(&it.text().unwrap_or_default())).collect();
    let files = body::files(&message, &original::look_at(&doms).shown);
    let read = |part: &MessagePart| MailFile {
        name: body::describe(part).name,
        bytes: part.decoded().into_owned(),
    };
    files.iter().map(read).collect()
}

//! Makes a letter from a draft, and the draft of an answer from a letter.

use jiff::tz::TimeZone;
use os_core::mail::{Draft, LetterPart, MailAccount, Person, Reply};
use os_core::{MailFile, OsError, tr, tr_with};

use super::addresses::{self, ascii};
use super::flow::words;
use super::read::{ReadLetter, read_letter};
use super::{answer, clean, headers, invite_reply, mime, show};

/// A letter that is ready for the server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outgoing {
    /// The addresses for the server. `Bcc` is only here, and not in `raw`.
    pub from: String,
    pub to: Vec<String>,
    pub raw: Vec<u8>,
}

/// The people in a line of a draft, such as `Ana <ana@a.example>, ben@b.example`. The error names the
/// part that is no address.
pub fn read_people(line: &str) -> Result<Vec<Person>, OsError> {
    addresses::read(line)
}

/// `original` is the letter that the draft answers or passes on. `message_id` is without brackets.
pub fn write_letter(
    account: &MailAccount,
    draft: &Draft,
    files: &[MailFile],
    original: Option<&[u8]>,
    at_ms: u64,
    message_id: &str,
) -> Result<Outgoing, OsError> {
    let read = |line: &str| read_people(line).and_then(|it| it.iter().map(for_servers).collect());
    let (to, cc, bcc): (Vec<Person>, Vec<Person>, Vec<Person>) =
        (read(&draft.to)?, read(&draft.cc)?, read(&draft.bcc)?);
    let mut receivers: Vec<String> = Vec::new();
    for person in to.iter().chain(&cc).chain(&bcc) {
        if !receivers.contains(&person.address) {
            receivers.push(person.address.clone());
        }
    }
    if receivers.is_empty() {
        return Err(OsError::Web(
            tr("Nobody would get this letter. Write an address in To").into(),
        ));
    }
    let from = sender(account)?;
    let original = original.map(read_letter);

    let mut raw = headers::date(at_ms);
    raw += &headers::people("From", std::slice::from_ref(&from));
    match (to.is_empty(), cc.is_empty()) {
        (true, true) => raw += "To: undisclosed-recipients:;\r\n",
        (true, false) => {}
        _ => raw += &headers::people("To", &to),
    }
    if !cc.is_empty() {
        raw += &headers::people("Cc", &cc);
    }
    raw += &headers::text("Subject", &draft.subject);
    raw += &ids(message_id, original.as_ref(), draft.forwards.is_none());
    raw += "MIME-Version: 1.0\r\n";

    let older = original.filter(|_| draft.with_original);
    let older = older.map(|it| older_letter(&it, draft.forwards.is_some(), &TimeZone::system()));
    let own = with_signature(&draft.body, &account.signature);
    let text = older.as_ref().map_or(own.clone(), |it| format!("{own}\n\n{}\n", show::as_text(it)));
    let mut page = show::typed_html(&own);
    if let Some(older) = &older {
        page += &format!("<br>\r\n{}", show::as_html(older));
    }
    let page = format!("<!DOCTYPE html>\r\n<html><body>{page}</body></html>\r\n");
    let parts = [mime::text("text/plain", "", &text), mime::text("text/html", "", &page)];
    let body = mime::multipart("multipart/alternative", message_id, &parts);
    if files.is_empty() {
        raw += &body;
    } else {
        let parts: Vec<String> = [body].into_iter().chain(files.iter().map(mime::file)).collect();
        raw += &mime::multipart("multipart/mixed", message_id, &parts);
    }
    Ok(Outgoing { from: from.address, to: receivers, raw: raw.into_bytes() })
}

fn for_servers(person: &Person) -> Result<Person, OsError> {
    let address = ascii(&person.address).ok_or_else(|| {
        let text = clean::clean_line(&person.address);
        OsError::Web(tr_with("“{text}” is no address for mail", &[("text", &text)]))
    })?;
    Ok(Person { address, name: person.name.clone() })
}

pub fn sender(account: &MailAccount) -> Result<Person, OsError> {
    for_servers(&Person { address: account.address.trim().into(), name: account.name.clone() })
}

/// The id of the letter, and of those that it follows.
fn ids(message_id: &str, original: Option<&ReadLetter>, is_answer: bool) -> String {
    let mut lines = headers::ids("Message-ID", [message_id.to_string()].iter());
    if let Some(original) = original.filter(|it| !it.message_id.is_empty()) {
        if is_answer {
            lines += &headers::ids("In-Reply-To", [original.message_id.clone()].iter());
        }
        // The first one and the last ones are enough for every program.
        let known = &original.references;
        let last = known.len().saturating_sub(20).max(1).min(known.len());
        let ids = known.iter().take(1).chain(&known[last..]).chain([&original.message_id]);
        lines += &headers::ids("References", ids);
    }
    lines
}

fn with_signature(body: &str, signature: &str) -> String {
    let body = clean::clean_text(body);
    let signature = clean::clean_text(signature);
    let body = body.trim_end();
    if signature.trim().is_empty() {
        body.into()
    } else {
        format!("{body}\n\n-- \n{}", signature.trim())
    }
}

/// The letter below a new one: quoted in an answer, or as it is in one that passes it on.
fn older_letter(older: &ReadLetter, is_forward: bool, here: &TimeZone) -> Vec<LetterPart> {
    let letter = &older.letter;
    let date = jiff::Timestamp::from_millisecond(i64::try_from(letter.at_ms).unwrap_or_default());
    let date = date.unwrap_or_default().to_zoned_datetime(here.clone()).strftime("%Y-%m-%d %H:%M");
    if !is_forward {
        let known = Some(&letter.from.name).filter(|it| !it.is_empty());
        let name = known.unwrap_or(&letter.from.address);
        let title = tr_with("On {date}, {name} wrote:", &[("date", &date), ("name", name)]);
        let title = LetterPart::Paragraph { words: words(&title, false) };
        return vec![title, LetterPart::Quote { parts: letter.parts.clone() }];
    }
    let people =
        |it: &[Person]| it.iter().map(headers::person_text).collect::<Vec<String>>().join(", ");
    let from = people(std::slice::from_ref(&letter.from));
    let title = tr_with(
        "---------- Forwarded message ----------\nFrom: {from}\nDate: {date}\nSubject: {subject}\nTo: {to}",
        &[
            ("from", &from),
            ("date", &date),
            ("subject", &letter.subject),
            ("to", &people(&letter.to)),
        ],
    );
    let mut parts = vec![LetterPart::Paragraph { words: words(&title, false) }];
    parts.extend(letter.parts.clone());
    parts
}

/// The answer to the invitation in a letter, for its organizer.
pub fn answer_invite(
    account: &MailAccount,
    letter: &[u8],
    reply: Reply,
    at_ms: u64,
    message_id: &str,
) -> Result<Outgoing, OsError> {
    let from = sender(account)?;
    let answer = invite_reply::write(&from, letter, reply, at_ms)?;
    let organizer = for_servers(&answer.organizer)?;
    let mut raw = headers::date(at_ms);
    raw += &headers::people("From", std::slice::from_ref(&from));
    raw += &headers::people("To", std::slice::from_ref(&organizer));
    raw += &headers::text("Subject", &answer.subject);
    raw += &ids(message_id, Some(&read_letter(letter)), true);
    raw += "MIME-Version: 1.0\r\n";
    let parts = [
        mime::text("text/plain", "", &answer.text),
        mime::text("text/calendar", "; method=REPLY", &answer.calendar),
    ];
    raw += &mime::multipart("multipart/alternative", message_id, &parts);
    Ok(Outgoing { from: from.address, to: vec![organizer.address], raw: raw.into_bytes() })
}

/// The start of an answer: who gets it, and what about. `own` are all addresses of the person.
pub fn start_answer(account: &MailAccount, own: &[String], letter: &[u8], all: bool) -> Draft {
    answer::start(account, own, &read_letter(letter).letter, all)
}

/// The start of a letter that passes another one on, with its files.
pub fn start_forward(account: &MailAccount, letter: &[u8]) -> (Draft, Vec<MailFile>) {
    let files = super::read::all_files(letter);
    (answer::forward(account, &read_letter(letter).letter, &files), files)
}

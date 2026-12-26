//! Which parts of a letter are its text, and which are files.

use std::collections::HashSet;

use mail_parser::{ContentType, Message, MessageParser, MessagePart, PartKind};
use os_core::mail::LetterFile;

use super::clean;

/// Limits against letters that are only there to keep the computer busy.
const MOST_PARTS: usize = 1000;
const DEEPEST: usize = 32;
const MOST_HEADER_BYTES: usize = 256 << 10;
/// Nobody attaches more by hand.
const MOST_FILES: usize = 500;

pub fn parse(raw: &[u8]) -> Option<Message<'_>> {
    MessageParser::new()
        .max_parts(MOST_PARTS)
        .max_depth(DEEPEST)
        .max_encoded_nesting(1)
        .max_headers(5000)
        .max_header_size(MOST_HEADER_BYTES)
        .max_header_values(20_000)
        .parse(raw)
}

/// The kind of a part in small letters, such as `text/calendar`.
pub fn kind(part: &MessagePart) -> String {
    if let PartKind::Message(_) = part.kind() {
        return "message/rfc822".into();
    }
    let of = |it: ContentType| format!("{}/{}", it.ctype(), it.subtype().unwrap_or_default());
    let kind = part.content_type().map(of).unwrap_or_default().to_lowercase();
    let is_kind =
        |it: char| it.is_ascii_alphanumeric() || matches!(it, '/' | '.' | '-' | '+' | '_');
    let is_known = kind.split('/').filter(|it| !it.is_empty()).count() == 2;
    if is_known && kind.len() < 100 && kind.chars().all(is_kind) {
        kind
    } else {
        "application/octet-stream".into()
    }
}

/// The parts of the text as a web page, with those in between that are only text. `None` when the
/// letter has no page.
pub fn pages<'m>(message: &'m Message) -> Option<Vec<MessagePart<'m>>> {
    let parts: Vec<_> = message.root().html_body().filter(is_text).collect();
    let has_page = parts.iter().any(|it| {
        matches!(it.kind(), PartKind::Html) && it.text().is_some_and(|text| !text.trim().is_empty())
    });
    has_page.then_some(parts)
}

/// The parts of the text for programs that show no pages.
pub fn texts<'m>(message: &'m Message) -> Vec<MessagePart<'m>> {
    message.root().text_body().filter(is_text).collect()
}

fn is_text(part: &MessagePart) -> bool {
    match part.kind() {
        PartKind::Html => true,
        // Others are a calendar, a page for phones or a table.
        PartKind::Text => part.content_type().is_none_or(|it| {
            !it.ctype().eq_ignore_ascii_case("text")
                || it.subtype().is_none_or(|it| {
                    ["plain", "enriched", "markdown"]
                        .iter()
                        .any(|kind| it.eq_ignore_ascii_case(kind))
                })
        }),
        _ => false,
    }
}

/// The parts with the calendar of an invitation.
pub fn calendars<'m>(message: &'m Message) -> Vec<MessagePart<'m>> {
    let is_calendar = |part: &MessagePart| {
        let name = part.attachment_name().unwrap_or_default().to_lowercase();
        kind(part) == "text/calendar" || kind(part) == "application/ics" || name.ends_with(".ics")
    };
    message.root().parts().filter(is_calendar).take(20).collect()
}

/// The attachments. `shown` are the ids of the pictures that the text shows.
pub fn files<'m>(message: &'m Message, shown: &HashSet<String>) -> Vec<MessagePart<'m>> {
    let root = message.root();
    let is_file = |part: &MessagePart| {
        if matches!(part.kind(), PartKind::Multipart) {
            return false;
        }
        let is_marked = part.content_disposition().is_some_and(|it| it.is_attachment());
        let is_body = (part.in_html_body() || part.in_text_body()) && is_text(part);
        let is_version =
            part.parent().is_some_and(|it| it.is_content_type("multipart", "alternative"));
        // A signature or a report that only programs read, and what is there without a word about it.
        let kind = kind(part);
        let is_for_programs = kind == "application/pgp-signature"
            || kind.ends_with("pkcs7-signature")
            || kind == "message/delivery-status"
            || kind == "text/rfc822-headers";
        let is_shown = [part.content_id(), part.content_location()]
            .into_iter()
            .flatten()
            .any(|it| shown.contains(it));
        !is_body && !is_shown && !is_for_programs && (is_marked || !is_version)
    };
    let is_root = |part: &MessagePart| part.id() == root.root_part().id();
    let is_empty =
        |part: &MessagePart| part.raw_body().is_empty() && part.attachment_name().is_none();
    let files = root.parts().filter(|it| is_file(it) && !(is_root(it) && is_empty(it)));
    files.take(MOST_FILES).collect()
}

/// The name, kind and size of a file.
pub fn describe(part: &MessagePart) -> LetterFile {
    let kind = kind(part);
    let subject = match part.kind() {
        PartKind::Message(inner) => inner.subject().map(|it| format!("{}.eml", clean::cut(it, 80))),
        _ => None,
    };
    let named = part.attachment_name().map(String::from).or(subject).unwrap_or_default();
    // A slash in a subject is no folder.
    let named =
        if part.attachment_name().is_none() { named.replace(['/', '\\'], "_") } else { named };
    let mut name = clean::file_name(&named, &kind);
    if kind == "message/rfc822" && !name.to_lowercase().ends_with(".eml") {
        name = clean::file_name(&format!("{name}.eml"), &kind);
    }
    let size = part.decoded_len() as u64;
    LetterFile { name, kind, size }
}

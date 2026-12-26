//! Letters in and out, with samples of what other programs write. All names in them are invented.

mod damage;
mod drawing;
mod hints;
mod invites;
mod originals;
mod pages;
mod reading;
mod senders;
mod threads;
mod writing;

use std::collections::HashSet;

use os_core::mail::{LetterPart, LetterWords, MailAccount, Person};

use super::flow::text_of;
use super::original::{OriginalPage, original_page, outside_pictures};
use super::read::{ReadLetter, read_letter};

pub const GMAIL: &str = include_str!("../samples/gmail_thread.eml");
pub const OUTLOOK: &str = include_str!("../samples/outlook_thread.eml");
pub const APPLE: &str = include_str!("../samples/apple_thread.eml");
pub const NEWSLETTER: &str = include_str!("../samples/newsletter.eml");
pub const CODE: &str = include_str!("../samples/code.eml");
pub const INVOICE: &str = include_str!("../samples/invoice.eml");
pub const GOOGLE_INVITE: &str = include_str!("../samples/google_invite.eml");
pub const OUTLOOK_INVITE: &str = include_str!("../samples/outlook_invite.eml");
pub const PHISHING: &str = include_str!("../samples/phishing.eml");
pub const BROKEN: &str = include_str!("../samples/broken.eml");
pub const FORWARD: &str = include_str!("../samples/forward.eml");

pub const SAMPLES: [&str; 11] = [
    GMAIL,
    OUTLOOK,
    APPLE,
    NEWSLETTER,
    CODE,
    INVOICE,
    GOOGLE_INVITE,
    OUTLOOK_INVITE,
    PHISHING,
    BROKEN,
    FORWARD,
];

/// As it comes from a server, wherever git put the sample.
pub fn read(sample: &str) -> ReadLetter {
    read_letter(&raw(sample))
}

pub fn raw(sample: &str) -> Vec<u8> {
    sample.replace("\r\n", "\n").replace('\n', "\r\n").into_bytes()
}

/// A letter as a page, in which every picture of the network is one that says where it is from.
pub fn original(raw: &[u8], pictures: bool) -> Option<OriginalPage> {
    let outside = if pictures { outside_pictures(raw) } else { HashSet::new() };
    let named = outside.into_iter().map(|url| (url.clone(), format!("data:{url}")));
    original_page(raw, named.collect())
}

/// A short letter with this kind of text.
pub fn letter(kind: &str, text: &str) -> ReadLetter {
    let head = "From: Ana <ana@a.example>\nTo: ben@b.example\nSubject: Hi\nMIME-Version: 1.0\n";
    read(&format!("{head}Content-Type: {kind}; charset=utf-8\n\n{text}"))
}

pub fn person(name: &str, address: &str) -> Person {
    Person { name: name.into(), address: address.into() }
}

pub fn account() -> MailAccount {
    MailAccount {
        id: "ben".into(),
        address: "ben@garden.example".into(),
        name: "Ben Soto".into(),
        ..Default::default()
    }
}

/// The parts in one line each, short enough to compare: `# heading`, `• item`, `> quote`, and
/// `*strong*` and `[text](link)` in them.
pub fn outline(parts: &[LetterPart]) -> Vec<String> {
    let words = |words: &[LetterWords]| {
        let piece = |it: &LetterWords| {
            let text = if it.strong { format!("*{}*", it.text) } else { it.text.clone() };
            it.link.as_ref().map_or(text.clone(), |link| format!("[{text}]({link})"))
        };
        words.iter().map(piece).collect::<String>()
    };
    let mut lines = Vec::new();
    for part in parts {
        match part {
            LetterPart::Heading { words: it } => lines.push(format!("# {}", words(it))),
            LetterPart::Paragraph { words: it } => lines.push(words(it)),
            LetterPart::Item { depth, mark, words: it } => {
                lines.push(format!("{}{mark} {}", "  ".repeat(*depth), words(it)));
            }
            LetterPart::Code { text } => lines.push(format!("`{text}`")),
            LetterPart::Quote { parts } => {
                lines.extend(outline(parts).iter().map(|it| format!("> {it}")));
            }
            LetterPart::Line => lines.push("---".into()),
        }
    }
    lines
}

pub fn plain(parts: &[LetterPart]) -> Vec<String> {
    let texts = parts.iter().filter_map(|it| match it {
        LetterPart::Paragraph { words } | LetterPart::Heading { words } => Some(text_of(words)),
        _ => None,
    });
    texts.collect()
}

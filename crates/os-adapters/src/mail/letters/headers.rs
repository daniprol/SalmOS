//! The header lines of a new letter. Nothing that is written into one can start another.

use mail_parser::DateTime;
use os_core::mail::Person;

use super::clean::{clean_address, clean_line};
use base64::prelude::{BASE64_STANDARD, Engine};

/// Programs should break lines here, and must before 998.
const WIDTH: usize = 76;

/// A line with text for people, such as the subject.
pub fn text(name: &str, value: &str) -> String {
    let value = clean_line(value);
    let is_plain = value.is_ascii() && !value.contains("=?");
    // One long word could not be broken.
    if is_plain && value.split(' ').all(|it| it.len() < WIDTH * 4) {
        return folded(name, value.split(' ').map(String::from));
    }
    folded(name, encoded(&value).into_iter())
}

/// A line with pieces that are ready, such as ids of letters.
pub fn folded(name: &str, pieces: impl Iterator<Item = String>) -> String {
    let mut line = format!("{name}:");
    let mut width = line.len();
    for piece in pieces.filter(|it| !it.is_empty()) {
        if width + 1 + piece.len() > WIDTH && width > name.len() + 1 {
            line += "\r\n";
            width = 0;
        }
        line.push(' ');
        line += &piece;
        width += 1 + piece.len();
    }
    line + "\r\n"
}

/// Text in letters that every server passes on (RFC 2047). Spaces between the words are not a part of it.
fn encoded(text: &str) -> Vec<String> {
    // 75 with `=?utf-8?B?` and `?=` around it, and a letter is never cut.
    const MOST_BYTES: usize = 42;
    let mut words = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.floor_char_boundary(MOST_BYTES.min(rest.len()));
        words.push(format!("=?utf-8?B?{}?=", BASE64_STANDARD.encode(&rest[..end])));
        rest = &rest[end..];
    }
    words
}

/// `Ana Díaz <ana@a.example>, ben@b.example`
pub fn people(name: &str, people: &[Person]) -> String {
    let count = people.len();
    let pieces = people.iter().enumerate().flat_map(|(at, it)| {
        let comma = if at + 1 < count { "," } else { "" };
        let address = clean_address(&it.address);
        let name = clean_line(&it.name);
        let mut pieces = if name.is_empty() {
            Vec::new()
        } else if name.is_ascii() && !name.contains("=?") && name.len() < WIDTH * 4 {
            vec![phrase(&name)]
        } else {
            encoded(&name)
        };
        let is_alone = pieces.is_empty();
        pieces.push(if is_alone {
            format!("{address}{comma}")
        } else {
            format!("<{address}>{comma}")
        });
        pieces
    });
    folded(name, pieces)
}

/// A name with quotes around it if it needs them.
pub fn phrase(name: &str) -> String {
    let is_plain = |it: char| it.is_alphanumeric() || " !#$%&'*+-/=?^_`{|}~".contains(it);
    if name.chars().all(is_plain) {
        return name.into();
    }
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The same way as people write them, for a line of a draft.
pub fn person_text(person: &Person) -> String {
    let name = clean_line(&person.name);
    let address = clean_address(&person.address);
    if name.is_empty() { address } else { format!("{} <{address}>", phrase(&name)) }
}

pub fn ids<'a>(name: &str, ids: impl Iterator<Item = &'a String>) -> String {
    let id = |it: &String| Some(clean_address(it)).filter(|it| !it.is_empty() && it.len() < 900);
    folded(name, ids.filter_map(id).map(|it| format!("<{it}>")))
}

/// In UTC, because the zone would tell everybody where the person is.
pub fn date(at_ms: u64) -> String {
    let seconds = i64::try_from(at_ms / 1000).unwrap_or_default();
    format!("Date: {}\r\n", DateTime::from_timestamp(seconds).to_rfc822())
}

/// The name of a file as a parameter, with all its letters (RFC 2231).
pub fn parameter(name: &str, value: &str) -> String {
    const PIECE: usize = 55;
    let is_plain = |it: char| it.is_ascii_alphanumeric() || " .-_()".contains(it);
    if value.chars().all(is_plain) && value.len() <= PIECE {
        return format!(";\r\n {name}=\"{value}\"");
    }
    let mut pieces = vec![String::from("utf-8''")];
    for byte in value.bytes() {
        let letter = if byte.is_ascii_alphanumeric() || b".-_".contains(&byte) {
            char::from(byte).to_string()
        } else {
            format!("%{byte:02X}")
        };
        match pieces.last_mut() {
            Some(last) if last.len() + letter.len() <= PIECE => *last += &letter,
            _ => pieces.push(letter),
        }
    }
    if let [only] = pieces.as_slice() {
        return format!(";\r\n {name}*={only}");
    }
    pieces.iter().enumerate().map(|(at, it)| format!(";\r\n {name}*{at}*={it}")).collect()
}

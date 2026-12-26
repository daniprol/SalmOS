//! The body of a new letter: its parts, written so that no server changes them on the way.

use base64::prelude::{BASE64_STANDARD, Engine};
use os_core::MailFile;

use super::clean::{file_name, kind_of};
use super::headers::parameter;

const WIDTH: usize = 76;

/// Text of a kind such as `text/plain`. `more` is for other parameters.
pub fn text(kind: &str, more: &str, text: &str) -> String {
    format!(
        "Content-Type: {kind}; charset=utf-8{more}\r\n\
         Content-Transfer-Encoding: quoted-printable\r\n\r\n{}",
        quoted_printable(text)
    )
}

pub fn file(file: &MailFile) -> String {
    let name = file_name(&file.name, "");
    // A letter must not be encoded when it says what it is (RFC 2046), so it goes as plain bytes.
    let kind = match kind_of(&name) {
        "message/rfc822" => "application/octet-stream",
        kind => kind,
    };
    let mut part = format!("Content-Type: {kind}{}\r\n", parameter("name", &name));
    part += &format!("Content-Disposition: attachment{}\r\n", parameter("filename", &name));
    part += "Content-Transfer-Encoding: base64\r\n\r\n";
    let encoded = BASE64_STANDARD.encode(&file.bytes);
    let mut rest = encoded.as_str();
    while !rest.is_empty() {
        let (line, after) = rest.split_at(WIDTH.min(rest.len()));
        part += line;
        part += "\r\n";
        rest = after;
    }
    part
}

/// Several parts in one. `kind` is such as `multipart/mixed`, and `id` is only for this letter.
pub fn multipart(kind: &str, id: &str, parts: &[String]) -> String {
    // No encoded text has these letters, so no part can end the others.
    let boundary = format!("=_{}_{:016x}", kind.trim_start_matches("multipart/"), number(id));
    let mut whole = format!("Content-Type: {kind};\r\n boundary=\"{boundary}\"\r\n\r\n");
    for part in parts {
        whole += &format!("--{boundary}\r\n{part}");
        if !part.ends_with("\r\n") {
            whole += "\r\n";
        }
    }
    whole + &format!("--{boundary}--\r\n")
}

/// The same number for the same text (FNV), so that a letter is the same whenever it is made.
fn number(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |number, byte| {
        (number ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Text in letters that every server passes on, with lines that are short enough. A person can still
/// read most of it.
fn quoted_printable(text: &str) -> String {
    let mut whole = String::with_capacity(text.len() + text.len() / 8);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    for (count, line) in text.split('\n').enumerate() {
        if count > 0 {
            whole += "\r\n";
        }
        let mut width = 0;
        let bytes = line.as_bytes();
        for (at, byte) in bytes.iter().enumerate() {
            let is_last = at + 1 == bytes.len();
            // Servers cut spaces off, take a point alone for the end, and change `From ` at the start.
            let is_plain = match byte {
                b' ' | b'\t' => !is_last,
                b'.' | b'F' => width > 0,
                b'=' => false,
                byte => byte.is_ascii_graphic(),
            };
            let size = if is_plain { 1 } else { 3 };
            if width + size > WIDTH - 1 {
                whole += "=\r\n";
                width = 0;
            }
            // At the start of a line that this just made, too.
            if is_plain && !(width == 0 && matches!(byte, b'.' | b'F')) {
                whole.push(char::from(*byte));
                width += 1;
            } else {
                whole += &format!("={byte:02X}");
                width += 3;
            }
        }
    }
    whole
}

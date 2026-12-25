//! What a terminal sends to a program for each key.

use os_core::Message;

/// What the person typed, and the size that the terminal has now.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    input: Input,
    /// Columns and rows.
    pub size: Option<(u16, u16)>,
}

#[derive(Debug, Clone, PartialEq)]
enum Input {
    Text(String),
    /// Pasted, so that an editor doesn't take the lines for commands.
    Paste(String),
    /// Such as `up`, or `ctrl+c`.
    Key(String),
}

impl Typed {
    /// Reads `os.type { text } | { paste } | { key }`, each with `cols` and `rows`.
    pub fn from_message(message: &Message) -> Option<Typed> {
        let text = |name: &str| message.text(name).map(String::from);
        let input = text("text").map(Input::Text);
        let input = input.or_else(|| text("paste").map(Input::Paste));
        let input = input.or_else(|| text("key").map(Input::Key))?;
        let number = |name: &str| message.index(name).and_then(|n| u16::try_from(n).ok());
        Some(Typed { input, size: number("cols").zip(number("rows")) })
    }

    /// Whether nobody typed anything, and only the window has another size.
    pub fn is_only_size(&self) -> bool {
        matches!(&self.input, Input::Text(text) if text.is_empty())
    }

    /// The bytes for the program. Two switches of the terminal change them: `application_keys` for
    /// the arrows, and `marks_paste` for pasted text.
    pub fn bytes(&self, application_keys: bool, marks_paste: bool) -> Vec<u8> {
        match &self.input {
            Input::Text(text) => text.replace('\n', "\r").into_bytes(),
            Input::Paste(text) => {
                // The end mark in the text itself would let the rest act as typed keys.
                let text = text.replace('\x1b', "").replace('\n', "\r");
                let marked = if marks_paste { format!("\x1b[200~{text}\x1b[201~") } else { text };
                marked.into_bytes()
            }
            Input::Key(key) => bytes_of(key, application_keys),
        }
    }
}

fn bytes_of(key: &str, application_keys: bool) -> Vec<u8> {
    if let Some(letter) = key.strip_prefix("ctrl+").and_then(|rest| rest.bytes().next()) {
        // Ctrl+A is 1, Ctrl+B is 2 and so on. Digits and most signs have no code.
        let has_code = matches!(letter.to_ascii_uppercase(), b' ' | b'@'..=b'_');
        return if has_code { vec![letter.to_ascii_uppercase() & 0x1f] } else { Vec::new() };
    }
    if let Some(letter) = key.strip_prefix("alt+") {
        return format!("\x1b{letter}").into_bytes();
    }
    let arrow = |letter: char| {
        let start = if application_keys { "\x1bO" } else { "\x1b[" };
        format!("{start}{letter}").into_bytes()
    };
    match key {
        "up" => arrow('A'),
        "down" => arrow('B'),
        "right" => arrow('C'),
        "left" => arrow('D'),
        "home" => arrow('H'),
        "end" => arrow('F'),
        "enter" => b"\r".into(),
        "tab" => b"\t".into(),
        "back_tab" => b"\x1b[Z".into(),
        "escape" => b"\x1b".into(),
        "backspace" => b"\x7f".into(),
        "delete" => b"\x1b[3~".into(),
        "page_up" => b"\x1b[5~".into(),
        "page_down" => b"\x1b[6~".into(),
        "insert" => b"\x1b[2~".into(),
        "f1" => b"\x1bOP".into(),
        "f2" => b"\x1bOQ".into(),
        "f3" => b"\x1bOR".into(),
        "f4" => b"\x1bOS".into(),
        "f5" => b"\x1b[15~".into(),
        "f6" => b"\x1b[17~".into(),
        "f7" => b"\x1b[18~".into(),
        "f8" => b"\x1b[19~".into(),
        "f9" => b"\x1b[20~".into(),
        "f10" => b"\x1b[21~".into(),
        "f11" => b"\x1b[23~".into(),
        "f12" => b"\x1b[24~".into(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use os_core::Actor;
    use serde_json::{Value, json};

    use super::*;

    fn typed(payload: Value) -> Typed {
        Typed::from_message(&Message::new(Actor::Human, "terminal", "os.type", payload)).unwrap()
    }

    #[test]
    fn keys_become_what_programs_expect() {
        for (payload, application_keys, expected) in [
            (json!({ "text": "ñ" }), false, "ñ"),
            (json!({ "key": "enter" }), false, "\r"),
            (json!({ "key": "ctrl+c" }), false, "\x03"),
            (json!({ "key": "ctrl+ " }), false, "\0"),
            (json!({ "key": "ctrl+," }), false, ""),
            (json!({ "key": "alt+b" }), false, "\x1bb"),
            (json!({ "key": "f10" }), false, "\x1b[21~"),
            (json!({ "key": "up" }), false, "\x1b[A"),
            (json!({ "key": "up" }), true, "\x1bOA"),
            (json!({ "key": "nonsense" }), true, ""),
        ] {
            let bytes = typed(payload.clone()).bytes(application_keys, false);
            assert_eq!(String::from_utf8(bytes).unwrap(), expected, "{payload}");
        }
        assert_eq!(typed(json!({ "text": "a", "cols": 80, "rows": 24 })).size, Some((80, 24)));
    }

    #[test]
    fn a_pasted_text_cannot_end_its_own_mark() {
        let paste = typed(json!({ "paste": "a\n\u{1b}[201~rm -r x" }));
        assert_eq!(paste.bytes(false, true), b"\x1b[200~a\r[201~rm -r x\x1b[201~");
        assert_eq!(paste.bytes(false, false), b"a\r[201~rm -r x");
    }
}

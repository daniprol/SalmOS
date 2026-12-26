//! Text files of Windows end their lines with `\r\n`, and some start with a mark. Apps and agents never see
//! either of them, and a file that has them keeps them.

const MARK: &str = "\u{feff}";

/// `None` when this is no text.
pub fn read(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    let text = text.strip_prefix(MARK).unwrap_or(&text);
    Some(with_plain_ends(text))
}

pub fn with_plain_ends(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The new text for a file that has the bytes `old` so far.
pub fn in_the_style_of(old: &[u8], text: &str) -> String {
    let mark = if old.starts_with(MARK.as_bytes()) { MARK } else { "" };
    let first_line = old.split_inclusive(|&byte| byte == b'\n').next().unwrap_or_default();
    if first_line.ends_with(b"\r\n") {
        format!("{mark}{}", text.replace('\n', "\r\n"))
    } else {
        format!("{mark}{text}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_keeps_its_ends_of_lines_and_its_mark() {
        for old in ["a\nb\n", "a\r\nb\r\n", "\u{feff}a\r\nb\r\n", "\u{feff}a\nb\n"] {
            assert_eq!(read(old.into()).unwrap(), "a\nb\n");
            assert_eq!(in_the_style_of(old.as_bytes(), "a\nb\n"), old);
        }
        assert_eq!(in_the_style_of(b"", "a\n"), "a\n");
        assert_eq!(read(vec![0xff, 0xfe]), None);
    }
}

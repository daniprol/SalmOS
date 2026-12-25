//! Turns the output of a command into plain lines. Programs also send codes for colors, cursor
//! movement and window titles, which mean nothing in a SalmOS window.

/// The rest of a longer line is cut.
const MAX_LINE: usize = 500;
const TAB_STOP: usize = 8;

pub fn plain_lines(output: &str) -> Vec<String> {
    without_escapes(output).lines().map(plain_line).collect()
}

/// Breaks long lines between two words.
pub fn wrapped(text: &str, columns: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.lines() {
        lines.push(String::new());
        for word in paragraph.split(' ') {
            let used = lines.last().map_or(0, |line| line.chars().count());
            if used > 0 && used + 1 + word.chars().count() > columns {
                lines.push(String::new());
            }
            if let Some(line) = lines.last_mut() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
        }
    }
    lines.join("\n")
}

/// A program that draws a progress bar goes back to the start of the line with `\r` and writes
/// over it. Only the last version counts.
fn plain_line(line: &str) -> String {
    let last_version = line.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default();
    let mut plain = String::new();
    let mut length = 0;
    for character in last_version.chars() {
        if length >= MAX_LINE {
            plain.push('…');
            break;
        }
        if character == '\t' {
            let spaces = TAB_STOP - length % TAB_STOP;
            plain.extend(std::iter::repeat_n(' ', spaces));
            length += spaces;
        } else if !character.is_control() {
            plain.push(character);
            length += 1;
        }
    }
    plain
}

fn without_escapes(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\x1b' {
            plain.push(character);
            continue;
        }
        match characters.next() {
            // Colors and cursor movement: parameters, then one letter or symbol.
            Some('[') => {
                characters.find(|end| ('@'..='~').contains(end));
            }
            // Window titles and links end with a bell or with another escape and a `\`.
            Some(']') => {
                if characters.find(|end| matches!(end, '\x07' | '\x1b')) == Some('\x1b') {
                    characters.next();
                }
            }
            // The choice of a character set.
            Some('(' | ')') => {
                characters.next();
            }
            _ => {}
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_for_real_terminals_disappear() {
        for (output, expected) in [
            ("\x1b[1;32mgreen\x1b[0m text", "green text"),
            ("\x1b]0;a title\x07after", "after"),
            ("\x1b]8;;https://a.b\x1b\\link\x1b]8;;\x1b\\", "link"),
            ("\x1b(Bplain\x08", "plain"),
            ("10%\r50%\r100%\r", "100%"),
            ("a\tb", "a       b"),
            ("ends with \x1b[", "ends with "),
        ] {
            assert_eq!(plain_lines(output), [expected], "{output:?}");
        }
    }

    #[test]
    fn a_reply_breaks_between_words() {
        assert_eq!(wrapped("one two three\n\nfour", 8), "one two\nthree\n\nfour");
        assert_eq!(wrapped("incomprehensible word", 8), "incomprehensible\nword");
    }

    #[test]
    fn lines_stay_apart_and_long_ones_are_cut() {
        assert_eq!(plain_lines("one\r\n\ntwo\n"), ["one", "", "two"]);
        assert_eq!(plain_lines(&"x".repeat(9999))[0].chars().count(), MAX_LINE + 1);
    }
}

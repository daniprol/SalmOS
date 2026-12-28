//! What the signs in a Markdown file mean on a page: which line is a title or belongs to a list, and which words
//! are bold or a link.
//!
//! The file stays as it is. A page hides the signs, and shows them in the line where the person writes.

use std::ops::Range;

use super::{LineKind, Mark, MarkLook};

type Found = Vec<(Range<usize>, MarkLook)>;

/// Reads one line that is not in a block of code.
pub fn read_line(text: &str) -> (LineKind, Vec<Mark>) {
    let (kind, start, is_hidden) = start_of(text);
    let mut found = Vec::new();
    if is_hidden {
        found.push((text.len() - text.trim_start().len()..start, MarkLook::Sign));
    }
    words(text, start..text.len(), &mut found);
    (kind, in_letters(text, found))
}

/// What kind of line it is, where its words begin, and whether a page hides what is before them.
pub(super) fn start_of(text: &str) -> (LineKind, usize, bool) {
    let line = text.trim_start();
    let inset = text.len() - line.len();
    let titles = line.len() - line.trim_start_matches('#').len();
    if (1..=6).contains(&titles) && line[titles..].starts_with(' ') {
        return (LineKind::Heading(titles as u8), inset + titles + 1, true);
    }
    if ["- ", "* ", "+ "].iter().any(|sign| line.starts_with(sign)) {
        return (LineKind::Bullet, inset + 2, true);
    }
    if line.starts_with("> ") {
        return (LineKind::Quote, inset + 2, true);
    }
    let digits = line.len() - line.trim_start_matches(|it: char| it.is_ascii_digit()).len();
    if digits > 0 && line[digits..].starts_with(". ") {
        return (LineKind::Numbered, inset + digits + 2, false);
    }
    // Only letters of equal width keep the columns of a table below each other.
    let kind = if line.starts_with('|') { LineKind::Code } else { LineKind::Plain };
    (kind, 0, false)
}

/// Finds what is special in a part of a line, also inside of something else that is.
fn words(text: &str, range: Range<usize>, found: &mut Found) {
    let mut at = range.start;
    while let Some(letter) = text[at..range.end].chars().next() {
        let rest = &text[at..range.end];
        if letter == '\\' && rest[1..].starts_with(|it: char| it.is_ascii_punctuation()) {
            found.push((at..at + 1, MarkLook::Sign));
            at += 2;
        } else if let Some((sign, look, inside)) = pair(text, at, rest) {
            let inner = at + sign..at + sign + inside;
            let end = inner.end + sign;
            found.extend([(at..inner.start, MarkLook::Sign), (inner.end..end, MarkLook::Sign)]);
            found.push((inner.clone(), look));
            if sign == 3 {
                found.push((inner.clone(), MarkLook::Italic));
            }
            if look != MarkLook::Code {
                words(text, inner, found);
            }
            at = end;
        } else if let Some((name, whole)) = link(rest) {
            let name = at + name.start..at + name.end;
            found.extend([
                (at..name.start, MarkLook::Sign),
                (name.end..at + whole, MarkLook::Sign),
                (name.clone(), MarkLook::Link),
            ]);
            words(text, name, found);
            at += whole;
        } else if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest.find(|it: char| it.is_whitespace() || ")>\"".contains(it));
            let end = at + end.unwrap_or(rest.len());
            found.push((at..end, MarkLook::Link));
            at = end;
        } else {
            at += letter.len_utf8();
        }
    }
}

/// The same signs around some words: how long the sign is, what it means, and how long the words are.
fn pair(text: &str, at: usize, rest: &str) -> Option<(usize, MarkLook, usize)> {
    let signs = [
        ("***", MarkLook::Bold),
        ("`", MarkLook::Code),
        ("**", MarkLook::Bold),
        ("__", MarkLook::Bold),
        ("~~", MarkLook::Struck),
        ("*", MarkLook::Italic),
        ("_", MarkLook::Italic),
    ];
    let first = signs.iter().position(|(sign, _)| rest.starts_with(sign))?;
    let found = closed(text, at, rest, signs[first]);
    if found.is_some() || first > 0 {
        return found;
    }
    // Three stars can also be the start of two styles that end in different places, as in `***a** b*`.
    let italic = closed(text, at, rest, ("*", MarkLook::Italic));
    let is_whole = |(sign, _, inside): &(usize, MarkLook, usize)| {
        rest[*sign..sign + inside].matches("**").count().is_multiple_of(2)
    };
    italic.filter(is_whole).or_else(|| closed(text, at, rest, ("**", MarkLook::Bold)))
}

/// The same for one sign that is there: where it ends.
fn closed(
    text: &str,
    at: usize,
    rest: &str,
    (sign, look): (&str, MarkLook),
) -> Option<(usize, MarkLook, usize)> {
    let is_word = |it: Option<char>| it.is_some_and(char::is_alphanumeric);
    let inner = &rest[sign.len()..];
    // `2 * 3` and `some_long_name` have no signs.
    let is_low = sign.starts_with('_');
    if inner.starts_with(' ') || is_low && is_word(text[..at].chars().next_back()) {
        return None;
    }
    let ends = |end: &usize| {
        let (before, after) = (&inner[..*end], &inner[*end + sign.len()..]);
        // One star is not half of two, and the last three of `**a *b***` close first what is inside.
        let is_other = sign == "*" && (after.starts_with('*') || before.ends_with('*'))
            || sign == "**" && after.starts_with('*');
        !before.is_empty()
            && !before.ends_with([' ', '\\'])
            && !is_other
            && !(is_low && is_word(after.chars().next()))
    };
    // Also those that share a letter: `**a *b***` ends with the last two stars of three.
    let places = inner.char_indices().map(|(at, _)| at).filter(|at| inner[*at..].starts_with(sign));
    let end = places.into_iter().find(ends);
    let end = end.or_else(|| {
        // The last one of `*a **b***` belongs to the first.
        let end = (sign == "*").then(|| inner.rfind("***"))?? + 2;
        (!inner.starts_with('*')).then_some(end)
    });
    end.map(|end| (sign.len(), look, end))
}

/// `[name](address)`, also with a `!` for a picture: where the name is, and how long all of it is.
fn link(rest: &str) -> Option<(Range<usize>, usize)> {
    // First, because looking through the rest of a long line for each letter takes seconds.
    let start = if rest.starts_with("![") { 2 } else { rest.starts_with('[').then_some(1)? };
    let middle = rest.find("](").filter(|middle| *middle > start)?;
    let end = middle + rest[middle..].find(')')? + 1;
    Some((start..middle, end))
}

/// Marks count letters, and everything here counts bytes.
fn in_letters(text: &str, mut found: Found) -> Vec<Mark> {
    if found.is_empty() {
        return Vec::new();
    }
    found.sort_by_key(|(range, _)| (range.start, range.end));
    let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let letter = |byte| starts.partition_point(|start| *start < byte);
    let marks = found.into_iter().map(|(it, look)| Mark {
        from: letter(it.start),
        to: letter(it.end),
        look,
    });
    marks.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kind of a line, and its parts as `text look`.
    fn read(text: &str) -> (LineKind, Vec<String>) {
        let (kind, marks) = read_line(text);
        let part = |mark: &Mark| -> String {
            text.chars().skip(mark.from).take(mark.to - mark.from).collect()
        };
        (kind, marks.iter().map(|mark| format!("{}|{:?}", part(mark), mark.look)).collect())
    }

    #[test]
    fn a_line_says_with_its_start_what_it_is() {
        assert_eq!(read("## Título"), (LineKind::Heading(2), vec!["## |Sign".into()]));
        assert_eq!(read("  - one"), (LineKind::Bullet, vec!["- |Sign".into()]));
        assert_eq!(read("> so"), (LineKind::Quote, vec!["> |Sign".into()]));
        assert_eq!(read("12. one"), (LineKind::Numbered, vec![]));
        assert_eq!(read("| a | b |").0, LineKind::Code);
        for plain in ["#tag", "-1", "1.5", "", "a - b"] {
            assert_eq!(read(plain), (LineKind::Plain, vec![]), "{plain}");
        }
    }

    #[test]
    fn words_have_looks_and_their_signs_can_hide() {
        let parts = |text| read(text).1;
        assert_eq!(parts("é **b** c"), ["**|Sign", "b|Bold", "**|Sign"]);
        assert_eq!(parts("`a*b*`"), ["`|Sign", "a*b*|Code", "`|Sign"]);
        assert_eq!(parts("[a](b) c"), ["[|Sign", "a|Link", "](b)|Sign"]);
        assert_eq!(parts("see https://a.b/c_d_e now"), ["https://a.b/c_d_e|Link"]);
        assert_eq!(
            parts("**a *b* c**"),
            ["**|Sign", "a *b* c|Bold", "*|Sign", "b|Italic", "*|Sign", "**|Sign"]
        );
        assert_eq!(parts("*a **b***").len(), 6);
        assert_eq!(parts("***a***"), ["***|Sign", "a|Bold", "a|Italic", "***|Sign"]);
        assert_eq!(parts("**a *b***").len(), 6);
        assert_eq!(parts("***a** b*")[2], "**a** b|Italic");
        assert_eq!(parts("***a* b**")[2], "*a* b|Bold");
        assert_eq!(parts(r"\*a*"), ["\\|Sign"]);
        for plain in ["2 * 3 * 4", "some_long_name", "**", "****", "* a*", "[a] (b)", "a*"] {
            assert_eq!(
                parts(plain).iter().filter(|it| !it.starts_with("* |")).count(),
                0,
                "{plain}"
            );
        }
    }

    #[test]
    fn no_text_breaks_it() {
        let parts =
            ["*", "**", "_", "`", "[", "](", ")", "\\", "é", " ", "#", "- ", "~~", "http://"];
        for one in parts {
            for two in parts {
                for three in parts {
                    for four in parts {
                        let text = [one, two, three, four, one].concat();
                        let (_, marks) = read_line(&text);
                        let end = text.chars().count();
                        assert!(marks.iter().all(|it| it.from < it.to && it.to <= end), "{text}");
                    }
                }
            }
        }
    }
}

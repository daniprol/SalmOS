//! Lists as office files have them: each line says which list it is in, how deep, and how its number is written. What
//! the number is comes from the lines above it, so it is always right.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{Line, LineKind};

/// Lists are not deeper in Word.
pub const MOST_LEVELS: usize = 9;

/// The place of a line in a list. A list of a file without lists, such as a new one, has only the level.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InList {
    /// Lines with the same number are in the same list, whatever is between them. 0 for a list that is not in
    /// the file yet: it is the one of the line above, or a new one.
    pub id: u32,
    /// How deep it is, from 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub level: u8,
    /// How its number is written, such as `{1}.{2}` or `({2:a})`. Each part in braces is the number at a level, from 1,
    /// as `1`, `a`, `A`, `i` or `I`. Empty for the usual way, and for lines without a number.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The first number at this level, when it isn't 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u32>,
}

fn is_zero(level: &u8) -> bool {
    *level == 0
}

impl InList {
    pub fn is_usual(&self) -> bool {
        *self == InList::default()
    }

    fn label(&self) -> &str {
        match (self.label.as_str(), self.level % 3) {
            ("", 0) => "{0}.",
            ("", 1) => "{0:a}.",
            ("", _) => "{0:i}.",
            (label, _) => label,
        }
    }
}

/// The numbers of the lines that have one, such as `3.`. The others have an empty text.
pub fn numbers_of(lines: &[Line]) -> Vec<String> {
    let mut lists: HashMap<u32, [Option<u32>; MOST_LEVELS]> = HashMap::new();
    let mut above = 0;
    let numbers = lines.iter().map(|line| {
        let has_number = line.kind == LineKind::Numbered || !line.list.label.is_empty();
        if !has_number {
            // Lines of another kind inside of a list don't end it.
            if line.list.id == 0 && line.kind != LineKind::Bullet {
                above = 0;
                lists.remove(&0);
            }
            return String::new();
        }
        let id = if line.list.id == 0 { above } else { line.list.id };
        above = id;
        let level = usize::from(line.list.level).min(MOST_LEVELS - 1);
        let counts = lists.entry(id).or_default();
        let start = line.list.start.unwrap_or(1);
        counts[level] = Some(counts[level].map_or(start, |count| count.saturating_add(1)));
        counts[level + 1..].fill(None);
        written(line.list.label(), counts, level)
    });
    numbers.collect()
}

/// `{0}` is the number at the level of the line itself.
fn written(label: &str, counts: &[Option<u32>; MOST_LEVELS], level: usize) -> String {
    let mut number = String::new();
    let mut rest = label;
    while let Some((before, part)) = rest.split_once('{') {
        let Some((part, behind)) = part.split_once('}') else { break };
        number.push_str(before);
        let (which, sign) = part.split_once(':').unwrap_or((part, "1"));
        let at = which.parse::<usize>().ok().map(|it| it.checked_sub(1).unwrap_or(level));
        let count = at.and_then(|at| counts.get(at)).map(|count| count.unwrap_or(1));
        number.extend(count.map(|count| in_signs(count, sign)));
        rest = behind;
    }
    number + rest
}

fn in_signs(count: u32, sign: &str) -> String {
    match sign {
        "a" => letters(count),
        "A" => letters(count).to_uppercase(),
        "i" => roman(count),
        "I" => roman(count).to_uppercase(),
        "01" => format!("{count:02}"),
        _ => count.to_string(),
    }
}

/// `a` to `z`, and then `aa` to `zz` as in Word.
fn letters(count: u32) -> String {
    let Some(index) = count.checked_sub(1) else { return "0".into() };
    let letter = char::from(b'a' + (index % 26) as u8);
    std::iter::repeat_n(letter, (index / 26 + 1).min(30) as usize).collect()
}

fn roman(count: u32) -> String {
    const SIGNS: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !(1..4000).contains(&count) {
        return count.to_string();
    }
    let (mut rest, mut number) = (count, String::new());
    for (worth, sign) in SIGNS {
        while rest >= worth {
            number.push_str(sign);
            rest -= worth;
        }
    }
    number
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: LineKind, id: u32, level: u8, label: &str) -> Line {
        let list = InList { id, level, label: label.into(), start: None };
        Line { kind, list, ..Line::from("x") }
    }

    #[test]
    fn numbers_count_on_in_their_list() {
        let own = |level| line(LineKind::Numbered, 0, level, "");
        let of = |id, level, label| line(LineKind::Numbered, id, level, label);
        let lines = [own(0), own(1), own(1), own(2), own(0), Line::from("text"), own(0)];
        assert_eq!(numbers_of(&lines), ["1.", "a.", "b.", "i.", "2.", "", "1."]);
        let lines = [
            of(7, 0, "{1}"),
            Line::from("text"),
            of(7, 1, "{1}.{2}"),
            of(3, 0, "({1:A})"),
            of(7, 1, "{1}.{2}"),
            own(0),
            of(7, 0, "{1}"),
            of(7, 1, "{1}.{2}"),
        ];
        let numbers = ["1", "", "1.1", "(A)", "1.2", "2.", "3", "3.1"];
        assert_eq!(numbers_of(&lines), numbers);
    }

    #[test]
    fn titles_can_have_numbers_and_lists_can_begin_anywhere() {
        let mut title = line(LineKind::Heading(1), 2, 0, "Chapter {1:I}");
        title.list.start = Some(4);
        let bullet = line(LineKind::Bullet, 5, 0, "");
        let numbers = numbers_of(&[title.clone(), bullet, title]);
        assert_eq!(numbers, ["Chapter IV", "", "Chapter V"]);
    }

    #[test]
    fn numbers_are_written_as_in_word() {
        assert_eq!([1, 26, 27, 53].map(letters), ["a", "z", "aa", "aaa"]);
        assert_eq!([4, 9, 1999, 5000].map(roman), ["iv", "ix", "mcmxcix", "5000"]);
        assert_eq!(written("{1:01}-{x}{", &[Some(3); MOST_LEVELS], 0), "03-{");
    }
}

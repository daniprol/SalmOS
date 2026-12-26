//! What the person types into the search: `from:ana has:file "last week" -newsletter`. Everything that is
//! no filter is searched for in the people, the subject and the text.
//!
//! Nothing here can be a mistake: what makes no sense as a filter is a word like any other.

use rusqlite::types::Value;

use super::shelves::bit;
use crate::mail::dates::read_day;

const DAY: u64 = 24 * 60 * 60 * 1000;
/// A letter counts as in no folder that matters without one of these.
const FOLDERS: [(&str, i64); 14] = [
    ("inbox", bit::INBOX),
    ("archive", bit::ARCHIVE),
    ("sent", bit::SENT),
    ("spam", bit::SPAM),
    ("junk", bit::SPAM),
    ("trash", bit::TRASH),
    ("bin", bit::TRASH),
    ("entrada", bit::INBOX),
    ("enviados", bit::SENT),
    ("papelera", bit::TRASH),
    ("gesendet", bit::SENT),
    ("papierkorb", bit::TRASH),
    ("corbeille", bit::TRASH),
    ("cestino", bit::TRASH),
];

/// A search as SQL about the table `letters`, called `l`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Search {
    /// For FTS5. Empty when there are only filters.
    pub matches: String,
    /// Conditions, each with its values in the place of `?`.
    pub conditions: Vec<(String, Vec<Value>)>,
    /// Whether it says itself which folder it is about.
    pub names_folder: bool,
}

/// Splits at spaces, but not between quotes. The first part is what was before the quotes: `from:`.
fn words_of(text: &str) -> Vec<(String, bool)> {
    let mut words = Vec::new();
    let (mut word, mut is_open, mut had_quotes) = (String::new(), false, false);
    for letter in text.chars() {
        match letter {
            '"' | '“' | '”' | '„' => {
                is_open = !is_open;
                had_quotes = true;
            }
            _ if letter.is_whitespace() && !is_open => {
                words.push((std::mem::take(&mut word), had_quotes));
                had_quotes = false;
            }
            _ => word.push(letter),
        }
    }
    words.push((word, had_quotes));
    words.retain(|(word, _)| !word.trim().is_empty());
    words
}

/// A phrase for FTS5. `None` when there is nothing in it to search for. The last word can go on, unless
/// the person put it between quotes.
fn phrase(text: &str, is_exact: bool) -> Option<String> {
    // An accent can be a character of its own.
    let counts = |it: char| it.is_alphanumeric() || matches!(it, '\u{300}'..='\u{36f}');
    let clean: String = text.chars().map(|it| if counts(it) { it } else { ' ' }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.is_empty() {
        return None;
    }
    Some(if is_exact { format!("\"{clean}\"") } else { format!("\"{clean}\"*") })
}

/// Every word on its own, for FTS5.
pub fn words_to_match(text: &str) -> Vec<String> {
    text.split_whitespace().filter_map(|word| phrase(word, false)).collect()
}

pub fn read(text: &str) -> Search {
    let mut search = Search::default();
    let mut matches = Vec::new();
    for (word, is_exact) in words_of(text) {
        let (is_not, word) = match word.strip_prefix('-') {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, word.as_str()),
        };
        let filter = word.split_once(':').filter(|(_, value)| !value.is_empty());
        let filter = filter.map(|(name, value)| (name.to_lowercase(), value));
        if let Some((name, value)) = &filter {
            if let Some((sql, values)) = condition(name, value) {
                let sql = if is_not { format!("NOT ({sql})") } else { sql };
                search.conditions.push((sql, values));
                search.names_folder |= name == "in" && !is_not;
                continue;
            }
        }
        let column = filter.as_ref().and_then(|(name, value)| Some((column(name)?, *value)));
        let wanted = match column {
            Some((column, value)) => {
                phrase(value, is_exact).map(|phrase| format!("{{{column}}} : {phrase}"))
            }
            None => phrase(word, is_exact),
        };
        match wanted {
            Some(wanted) if is_not => search.conditions.push((
                "l.id NOT IN (SELECT rowid FROM words WHERE words MATCH ?)".into(),
                vec![Value::Text(wanted)],
            )),
            Some(wanted) => matches.push(wanted),
            None => {}
        }
    }
    search.matches = matches.join(" AND ");
    search
}

/// Filters that are words in a part of the letter.
fn column(name: &str) -> Option<&'static str> {
    Some(match name {
        "from" => "sender",
        "to" => "receivers copies",
        "cc" => "copies",
        "subject" => "subject",
        _ => return None,
    })
}

fn condition(name: &str, value: &str) -> Option<(String, Vec<Value>)> {
    let value = value.trim();
    let small = value.to_lowercase();
    let time = |ms: u64| vec![Value::Integer(i64::try_from(ms).unwrap_or(i64::MAX))];
    Some(match (name, small.as_str()) {
        ("has", "file" | "files" | "attachment") => ("l.has_files = 1".into(), Vec::new()),
        ("is", "unread") => ("l.unread = 1".into(), Vec::new()),
        ("is", "read") => ("l.unread = 0".into(), Vec::new()),
        ("is", "starred" | "star") => ("l.starred = 1".into(), Vec::new()),
        ("is", "bulk") => ("l.is_bulk = 1".into(), Vec::new()),
        ("before", day) => ("l.at_ms < ?".into(), time(read_day(day)?)),
        // The day itself doesn't count, as with `before`.
        ("after", day) => ("l.at_ms >= ?".into(), time(read_day(day)? + DAY)),
        ("larger", size) => ("l.size > ?".into(), time(read_size(size)?)),
        ("smaller", size) => ("l.size < ?".into(), time(read_size(size)?)),
        ("in", folder) => match FOLDERS.iter().find(|(name, _)| *name == folder) {
            Some((_, bit)) => (format!("l.seen_in & {bit} != 0"), Vec::new()),
            None => (
                "EXISTS (SELECT 1 FROM places p JOIN folders f ON f.id = p.folder
                 WHERE p.letter = l.id AND instr(lower(f.name), lower(?)) > 0)"
                    .into(),
                vec![Value::Text(value.into())],
            ),
        },
        _ => return None,
    })
}

/// `5M`, `300kb` or a number of bytes.
fn read_size(text: &str) -> Option<u64> {
    let end = text.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(text.len());
    let number: u64 = text[..end].parse().ok()?;
    let unit = match text[end..].trim_end_matches('b') {
        "" => 1,
        "k" => 1024,
        "m" => 1024 * 1024,
        "g" => 1024 * 1024 * 1024,
        _ => return None,
    };
    number.checked_mul(unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_and_words_become_a_query() {
        let search =
            read("from:ana Rechnung \"last week\" -spam* has:file is:unread before:2026-01-31");
        assert_eq!(search.matches, "{sender} : \"ana\"* AND \"Rechnung\"* AND \"last week\"");
        assert_eq!(search.conditions.len(), 4);
        assert_eq!(search.conditions[0].1, [Value::Text("\"spam\"*".into())]);
        assert!(!search.names_folder && read("in:trash x").names_folder);
        assert_eq!(read("from:\"Ana María\"").matches, "{sender} : \"Ana María\"");
        assert_eq!(read("larger:5M").conditions[0].1, [Value::Integer(5 * 1024 * 1024)]);
    }

    #[test]
    fn what_is_no_filter_is_a_word() {
        assert_eq!(read("before:tomorrow").matches, "\"before tomorrow\"*");
        assert_eq!(read("https://a.example/?b").matches, "\"https a example b\"*");
        for empty in ["", "  ", "\"", "-", "*** ( ) :", "- \" \""] {
            assert_eq!(read(empty), Search::default(), "{empty}");
        }
    }
}

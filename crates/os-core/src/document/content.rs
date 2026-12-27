//! What the words in a cell mean: a number, a day, a formula, or only words. The words are what the person typed, and
//! nothing else is stored. So a file, a formula and a sorted column all ask here.

use super::dates::{self, Moment};

/// What a cell has. Dates are numbers, as in every spreadsheet: the days since the end of 1899.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    /// Such as `#N/A`.
    Error(String),
    /// Without `=`.
    Formula(String),
}

/// How the numbers of a format are written down, as far as it matters for typing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberKind {
    Plain,
    Percent,
    Moment(Moment),
}

/// A line break in a cell of a [`Row`](super::LineKind::Row), where each row is one line.
pub const BREAK: char = '\u{2028}';
/// In front of words that would be something else without it, such as `'=x`.
const AS_WORDS: char = '\'';
const ERRORS: [&str; 7] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A"];
const CURRENCIES: [char; 4] = ['$', '€', '£', '¥'];
/// From here on, a number is shorter with an exponent.
const LARGE: f64 = 1e21;
const SMALL: f64 = 1e-7;

/// Whether a file with this sign between its cells comes from a country where `1,5` is one and a half.
pub fn has_comma(separator: char) -> bool {
    separator == ';'
}

/// What `words` mean, and the format that they ask for, such as `0%` for `5%`. With `has_comma`, `1,5` is one and a
/// half and not fifteen, as in many countries.
pub fn meaning(words: &str, has_comma: bool) -> (Content, Option<String>) {
    let plain = |content| (content, None);
    if words.is_empty() {
        return plain(Content::Empty);
    }
    if let Some(rest) = words.strip_prefix(AS_WORDS) {
        return plain(Content::Text(rest.into()));
    }
    if let Some(formula) = words.strip_prefix('=').filter(|formula| !formula.trim().is_empty()) {
        return plain(Content::Formula(formula.into()));
    }
    let trimmed = words.trim();
    if let Some((number, format)) = number_in(trimmed, has_comma) {
        return (Content::Number(number), format);
    }
    let upper = trimmed.to_ascii_uppercase();
    match upper.as_str() {
        "TRUE" => plain(Content::Bool(true)),
        "FALSE" => plain(Content::Bool(false)),
        _ if ERRORS.contains(&upper.as_str()) => plain(Content::Error(upper)),
        _ => plain(Content::Text(words.into())),
    }
}

/// The words that a person sees when they open a cell with this content and format. [`meaning`] reads them back.
pub fn words_for(content: &Content, format: Option<&str>) -> String {
    match content {
        Content::Empty => String::new(),
        Content::Number(number) => number_words(*number, format.map_or(NumberKind::Plain, kind_of)),
        Content::Bool(is_true) => if *is_true { "TRUE" } else { "FALSE" }.into(),
        Content::Error(error) => error.clone(),
        Content::Formula(formula) => format!("={}", in_one_line(formula)),
        Content::Text(text) => {
            let text = in_one_line(text);
            let is_text = matches!(meaning(&text, false).0, Content::Text(read) if read == text);
            if is_text || text.is_empty() { text } else { format!("{AS_WORDS}{text}") }
        }
    }
}

fn in_one_line(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\n', '\r'], &BREAK.to_string())
}

/// What a format of Excel is about, such as `dd/mm/yyyy` or `0.0%`.
pub fn kind_of(format: &str) -> NumberKind {
    let mut letters = String::new();
    let mut signs = format.split(';').next().unwrap_or_default().chars();
    while let Some(sign) = signs.next() {
        match sign {
            '"' => {
                signs.by_ref().find(|sign| *sign == '"');
            }
            '\\' | '_' | '*' => {
                signs.next();
            }
            // Such as `[Red]` and `[$€-407]`. Only hours and minutes that go on counting matter here.
            '[' => {
                let inside: String = signs.by_ref().take_while(|sign| *sign != ']').collect();
                let inside = inside.to_lowercase();
                if inside.chars().all(|sign| "hms".contains(sign)) {
                    letters.push_str(&inside);
                }
            }
            sign => letters.extend(sign.to_lowercase()),
        }
    }
    if letters.contains("general") {
        return NumberKind::Plain;
    }
    let has = |any: &str| letters.contains(|sign| any.contains(sign));
    match (has("yd") || has("m") && !has("hs"), has("hs")) {
        (true, true) => NumberKind::Moment(Moment::DayAndTime),
        (true, false) => NumberKind::Moment(Moment::Day),
        (false, true) => NumberKind::Moment(Moment::Time),
        (false, false) if has("%") => NumberKind::Percent,
        (false, false) => NumberKind::Plain,
    }
}

/// A number with as many digits as it needs.
fn number_words(number: f64, kind: NumberKind) -> String {
    let plain = |number: f64| match number.abs() {
        0.0 => "0".into(),
        size if size >= LARGE || size < SMALL => format!("{number:E}"),
        _ => number.to_string(),
    };
    let special = match kind {
        NumberKind::Plain => None,
        NumberKind::Percent => {
            // Two digits of the number go away, and 0.07 * 100 isn't 7 for a computer.
            let percent = format!("{:.13}", number * 100.0);
            Some(format!("{}%", percent.trim_end_matches('0').trim_end_matches('.')))
        }
        NumberKind::Moment(moment) => dates::words(number, moment),
    };
    // Only words that mean exactly the same.
    let is_same = |words: &String| number_in(words, false).is_some_and(|(read, _)| read == number);
    special.filter(is_same).unwrap_or_else(|| plain(number))
}

fn number_in(words: &str, has_comma: bool) -> Option<(f64, Option<String>)> {
    if !words.contains(|sign: char| sign.is_ascii_digit()) {
        return None;
    }
    if let Some((number, moment)) = dates::read(words) {
        return Some((number, Some(moment.format().into())));
    }
    let (is_negative, rest) = match words.strip_prefix(['-', '+']) {
        Some(rest) => (words.starts_with('-'), rest),
        None => (false, words),
    };
    let sign = if is_negative { -1.0 } else { 1.0 };
    let decimals = |digits: &str| if digits.contains(['.', ',']) { ".00" } else { "" };
    if let Some(digits) = rest.strip_suffix('%') {
        let number = digits_in(digits.trim_end(), has_comma)?;
        // Reading `7` and `E-2` together rounds only once.
        let number: f64 = format!("{number:E}").parse::<f64>().ok()? / 100.0;
        return Some((sign * number, Some(format!("0{}%", decimals(digits)))));
    }
    for currency in CURRENCIES {
        let (digits, format) = if let Some(digits) = rest.strip_prefix(currency) {
            (digits, format!("\"{currency}\"#,##0{}", decimals(digits)))
        } else if let Some(digits) = rest.strip_suffix(currency) {
            (digits, format!("#,##0{} \"{currency}\"", decimals(digits)))
        } else {
            continue;
        };
        return Some((sign * digits_in(digits.trim(), has_comma)?, Some(format)));
    }
    Some((sign * digits_in(rest, has_comma)?, None))
}

/// Reads `1250.5`, `1,250.50`, `1.250,50` and `2E5`. Numbers such as `007` are names of something.
fn digits_in(digits: &str, has_comma: bool) -> Option<f64> {
    if !digits.starts_with(|sign: char| sign.is_ascii_digit() || matches!(sign, '.' | ',')) {
        return None;
    }
    let (body, exponent) = match digits.find(['E', 'e']) {
        Some(at) => digits.split_at(at),
        None => (digits, ""),
    };
    let point = match (body.rfind('.'), body.rfind(',')) {
        (Some(point), Some(comma)) => {
            if point > comma {
                '.'
            } else {
                ','
            }
        }
        (None, Some(_)) if has_comma || !is_grouped(body, ',') => ',',
        (Some(_), None) if has_comma && is_grouped(body, '.') => ',',
        _ => '.',
    };
    let group = if point == '.' { ',' } else { '.' };
    let (whole, part) = body.split_once(point).unwrap_or((body, ""));
    let is_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let is_whole = is_digits(whole) || is_grouped(whole, group);
    let is_name = whole.len() > 1 && whole.starts_with('0');
    if !is_whole || !is_digits(part) || is_name || whole.is_empty() && part.is_empty() {
        return None;
    }
    let number: f64 = format!("0{}.{part}0{exponent}", whole.replace(group, "")).parse().ok()?;
    number.is_finite().then_some(number)
}

/// Whether there are three digits after each sign, as in `1,250,000`.
fn is_grouped(text: &str, group: char) -> bool {
    let mut parts = text.split(group);
    let is_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let first = parts.next().unwrap_or_default();
    let is_start = (1..=3).contains(&first.len()) && is_digits(first);
    is_start && text.contains(group) && parts.all(|part| part.len() == 3 && is_digits(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(words: &str) -> Option<f64> {
        match meaning(words, false).0 {
            Content::Number(number) => Some(number),
            _ => None,
        }
    }

    #[test]
    fn numbers_are_read_as_people_write_them() {
        let numbers = [
            ("5", 5.0),
            ("-1,250.50", -1250.5),
            ("1.250,50", 1250.5),
            ("1,5", 1.5),
            ("1,250", 1250.0),
            (".5", 0.5),
            ("2E3", 2000.0),
            ("7%", 0.07),
            ("$12", 12.0),
            ("12,50 €", 12.5),
            ("-$3", -3.0),
        ];
        for (words, expected) in numbers {
            assert_eq!(number(words), Some(expected), "{words}");
        }
        for words in ["007", "1,25,0", "5th", "1.2.3", "-", "E5", "1e", "12 34", "+", "%", "1e999"]
        {
            assert_eq!(number(words), None, "{words}");
        }
        assert_eq!(meaning("1,250", true).0, Content::Number(1.25));
        assert_eq!(meaning("1.250", true).0, Content::Number(1250.0));
    }

    #[test]
    fn words_can_ask_for_a_format() {
        let format = |words| meaning(words, false).1;
        let asked = ["7%", "7.5%", "$5", "5.20 €", "5"].map(format);
        let formats = [Some("0%"), Some("0.00%"), Some("\"$\"#,##0"), Some("#,##0.00 \"€\""), None];
        assert_eq!(asked, formats.map(|format| format.map(String::from)));
        assert_eq!(format("2026-12-27").as_deref(), Some("yyyy-mm-dd"));
    }

    #[test]
    fn formulas_and_words_are_told_apart() {
        assert_eq!(meaning("=A1+1", false).0, Content::Formula("A1+1".into()));
        for words in ["=", "a", " a", "- milk"] {
            assert_eq!(meaning(words, false).0, Content::Text(words.into()));
        }
        assert_eq!(meaning("'=A1", false).0, Content::Text("=A1".into()));
        assert_eq!(meaning("true", false).0, Content::Bool(true));
        assert_eq!(meaning("#n/a", false).0, Content::Error("#N/A".into()));
    }

    #[test]
    fn what_a_file_has_can_be_opened_and_typed_again() {
        let all = [
            (Content::Empty, None),
            (Content::Text("5".into()), None),
            (Content::Text("'a".into()), None),
            (Content::Text("two words".into()), None),
            (Content::Text("=1".into()), None),
            (Content::Bool(false), None),
            (Content::Number(0.1 + 0.2), None),
            (Content::Number(-1.5e300), None),
            (Content::Number(1e-9), None),
            (Content::Number(0.07), Some("0%")),
            (Content::Number(1.0 / 3.0), Some("0.0%")),
            (Content::Number(46383.0), Some("dd/mm/yyyy")),
            (Content::Number(46383.8125), Some("d mmm yyyy hh:mm")),
            (Content::Number(0.123456), Some("hh:mm")),
            (Content::Number(-4.0), Some("d mmm")),
            (Content::Formula("A1".into()), Some("0%")),
        ];
        for (content, format) in all {
            let words = words_for(&content, format);
            assert_eq!(meaning(&words, false).0, content, "{words}");
        }
        assert_eq!(words_for(&Content::Number(0.07), Some("0%")), "7%");
        assert_eq!(words_for(&Content::Number(46383.0), Some("d.m.yy")), "2026-12-27");
        assert_eq!(words_for(&Content::Text("two\nlines".into()), None), "two\u{2028}lines");
    }

    #[test]
    fn formats_say_what_they_are_about() {
        let moments = ["dd/mm/yyyy", "[$-409]d mmm", "h:mm AM/PM", "[h]:mm", "m/d/yy h:mm"];
        let kinds = [Moment::Day, Moment::Day, Moment::Time, Moment::Time, Moment::DayAndTime];
        for (format, kind) in moments.into_iter().zip(kinds) {
            assert_eq!(kind_of(format), NumberKind::Moment(kind), "{format}");
        }
        for format in ["General", "#,##0.00", "0.00 \"days\"", "[Red]0", "0\\d", "#,##0 [$€-407]"]
        {
            assert_eq!(kind_of(format), NumberKind::Plain, "{format}");
        }
        assert_eq!(kind_of("0.0%"), NumberKind::Percent);
    }
}

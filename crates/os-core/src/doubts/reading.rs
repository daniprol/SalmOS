//! Finds amounts, dates and accounts in a text, in the ways that people write them.

use crate::calendar::{Date, month_called};

/// A value in a text.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// As it is written.
    pub text: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// In cents.
    Amount(i64),
    /// The days that it can be. There are two when day and month can be swapped.
    Date(Vec<Date>),
    /// Without spaces.
    Account(String),
}

const SIGNS: [char; 4] = ['€', '$', '£', '¥'];
const CURRENCIES: [&str; 10] =
    ["eur", "euro", "euros", "usd", "dollar", "dollars", "gbp", "pounds", "chf", "yen"];
/// The shortest and the longest IBAN.
const ACCOUNT: std::ops::RangeInclusive<usize> = 15..=34;

impl Found {
    pub fn is_same(&self, other: &Found) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Date(one), Kind::Date(two)) => one.iter().any(|day| two.contains(day)),
            (one, two) => one == two,
        }
    }
}

/// All of them, in their order.
pub fn found_in(text: &str) -> Vec<Found> {
    let words = words_of(text);
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let rest = &words[at..];
        let next = account_at(rest).or_else(|| date_at(rest)).or_else(|| amount_at(rest));
        let Some((kind, count)) = next else {
            at += 1;
            continue;
        };
        let (first, last) = (words[at], words[at + count - 1]);
        let start = first.as_ptr() as usize - text.as_ptr() as usize;
        let end = last.as_ptr() as usize - text.as_ptr() as usize + last.len();
        found.push(Found { text: text[start..end].into(), kind });
        at += count;
    }
    found
}

pub fn dates_in(text: &str) -> Vec<Date> {
    let days = found_in(text).into_iter().filter_map(|it| match it.kind {
        Kind::Date(days) => Some(days),
        _ => None,
    });
    days.flatten().collect()
}

pub fn account_in(text: &str) -> Option<String> {
    found_in(text).into_iter().find_map(|it| match it.kind {
        Kind::Account(account) => Some(account),
        _ => None,
    })
}

/// The cents of a text that is only a number, with or without a currency.
pub fn amount(text: &str) -> Option<i64> {
    let is_sign = |it: char| SIGNS.contains(&it) || it.is_alphabetic() || it.is_whitespace();
    cents(text.trim_matches(is_sign)).map(|(cents, _)| cents)
}

/// The words without the marks around them, but with a currency sign.
fn words_of(text: &str) -> Vec<&str> {
    let is_around = |it: char| !it.is_alphanumeric() && !SIGNS.contains(&it) && it != '-';
    let words = text.split_whitespace().map(|word| {
        let word = word.trim_matches(is_around);
        if word.starts_with('-') && !word[1..].starts_with(|it: char| it.is_ascii_digit()) {
            word.trim_matches('-')
        } else {
            word.trim_end_matches('-')
        }
    });
    words.filter(|word| !word.is_empty()).collect()
}

/// `ES45 0081 0550 6000 0117 2239`, or the same without spaces.
fn account_at(words: &[&str]) -> Option<(Kind, usize)> {
    let start = words.first()?.as_bytes();
    let is_start = start.len() >= 4
        && start[..2].iter().all(u8::is_ascii_uppercase)
        && start[2..4].iter().all(u8::is_ascii_digit);
    if !is_start {
        return None;
    }
    let mut account = String::new();
    let mut count = 0;
    for word in words {
        let is_part = word.bytes().all(|it| it.is_ascii_uppercase() || it.is_ascii_digit())
            && (count == 0 || word.len() <= 4);
        if !is_part || account.len() + word.len() > *ACCOUNT.end() {
            break;
        }
        account.push_str(word);
        count += 1;
        // Only the last group is shorter.
        if word.len() < 4 {
            break;
        }
    }
    ACCOUNT.contains(&account.len()).then_some((Kind::Account(account), count))
}

/// `2026-01-14`, `14/01/2026`, `14 January 2026` or `January 14, 2026`.
fn date_at(words: &[&str]) -> Option<(Kind, usize)> {
    if let Some(day) = Date::read(words[0]) {
        return Some((Kind::Date(vec![day]), 1));
    }
    if let Some(days) = with_numbers(words[0]) {
        return Some((Kind::Date(days), 1));
    }
    // In Spanish and Portuguese it is `14 de enero de 2026`.
    let mut parts =
        words.iter().enumerate().filter(|(_, word)| !matches!(**word, "de" | "del" | "of"));
    let ((_, one), (_, two), (last, three)) = (parts.next()?, parts.next()?, parts.next()?);
    let year = year_in(three)?;
    let (day, month) = match (month_named(one), month_named(two)) {
        (Some(month), _) => (two, month),
        (_, Some(month)) => (one, month),
        _ => return None,
    };
    let day = day.trim_end_matches(|it: char| it.is_alphabetic() || it == '.');
    let date = date_of(year, month, day.parse().ok()?)?;
    Some((Kind::Date(vec![date]), last + 1))
}

fn month_named(word: &str) -> Option<i64> {
    let word = word.trim_end_matches('.');
    let is_name = word.chars().count() >= 3 && word.chars().all(char::is_alphabetic);
    if is_name { month_called(word) } else { None }
}

fn with_numbers(word: &str) -> Option<Vec<Date>> {
    let sign = ['/', '.', '-'].into_iter().find(|sign| word.matches(*sign).count() == 2)?;
    let mut parts = word.split(sign);
    let mut small = || parts.next().filter(|it| it.len() <= 2)?.parse::<i64>().ok();
    let (one, two) = (small()?, small()?);
    let year = year_in(parts.next()?)?;
    let mut days: Vec<Date> =
        [date_of(year, two, one), date_of(year, one, two)].into_iter().flatten().collect();
    days.dedup();
    (!days.is_empty()).then_some(days)
}

fn year_in(word: &str) -> Option<i64> {
    let year: i64 = word.parse().ok()?;
    match word.len() {
        2 => Some(2000 + year),
        4 => Some(year),
        _ => None,
    }
}

fn date_of(year: i64, month: i64, day: i64) -> Option<Date> {
    Date::read(&format!("{year:04}-{month:02}-{day:02}"))
}

/// A number with a currency, or one that has cents.
fn amount_at(words: &[&str]) -> Option<(Kind, usize)> {
    let word = words[0];
    let is_currency = |word: &&str| {
        let lower = word.to_lowercase();
        CURRENCIES.contains(&&*lower) || word.chars().all(|it| SIGNS.contains(&it))
    };
    let number = word.trim_matches(SIGNS);
    let has_sign = number.len() < word.len();
    if number.is_empty() || is_currency(&word) {
        // `EUR 1,900`
        let (cents, _) = cents(words.get(1)?)?;
        return Some((Kind::Amount(cents), 2));
    }
    let (cents, has_cents) = cents(number)?;
    let is_next = !has_sign && words.get(1).is_some_and(is_currency);
    (has_sign || is_next || has_cents).then_some((Kind::Amount(cents), if is_next { 2 } else { 1 }))
}

/// A number in cents, and whether it says some. Both `1,381.49` and `1.381,49` are the same: the last sign with two
/// digits after it is before the cents.
fn cents(number: &str) -> Option<(i64, bool)> {
    let digits = number.strip_prefix(['-', '+']).unwrap_or(number);
    let is_number = digits.starts_with(|it: char| it.is_ascii_digit())
        && digits.chars().all(|it| it.is_ascii_digit() || matches!(it, '.' | ',' | '\''));
    if !is_number || digits.len() > 15 {
        return None;
    }
    let (whole, part) = match digits.rsplit_once(['.', ',']) {
        Some((whole, part)) if part.len() <= 2 => (whole, part),
        _ => (digits, ""),
    };
    let mut groups = whole.split(['.', ',', '\'']);
    let first = groups.next().unwrap_or_default();
    let mut all = String::from(first);
    for group in groups {
        // `10.12.2026` and `3.14.1` are no amounts.
        if group.len() != 3 {
            return None;
        }
        all.push_str(group);
    }
    let cents = all.parse::<i64>().ok()? * 100 + format!("{part:0<2}").parse::<i64>().ok()?;
    Some((if number.starts_with('-') { -cents } else { cents }, part.len() == 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        found_in(text).into_iter().map(|it| it.text).collect()
    }

    #[test]
    fn values_are_found_in_sentences() {
        let text =
            "Pay 1.381,49 € (net 1,141.73) by 14/01/2026 to ES45 0081 0550 6000 0117 2239, please.";
        let found = ["1.381,49 €", "1,141.73", "14/01/2026", "ES45 0081 0550 6000 0117 2239"];
        assert_eq!(texts(text), found);
        assert_eq!(texts("EUR 20, $5, -3.50 and 7 pounds"), ["EUR 20", "$5", "-3.50", "7 pounds"]);
        assert_eq!(
            texts("on January 14, 2026 or 15 January 2026"),
            ["January 14, 2026", "15 January 2026"]
        );
    }

    #[test]
    fn other_numbers_are_nothing_special() {
        for text in [
            "22% off",
            "version 0.7.0",
            "178 cm",
            "12:30",
            "F-26/2343",
            "3 tasks",
            "–",
            "- a",
            "--",
        ] {
            assert!(texts(text).is_empty(), "{text}: {:?}", texts(text));
        }
    }
}

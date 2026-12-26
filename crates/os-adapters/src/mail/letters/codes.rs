//! Finds the code to sign in somewhere, in letters of all languages of SalmOS. A letter has many numbers,
//! so this only takes one that is near a word for it, and that is nothing else.

use super::code_words::{CODES, COUNTED, OTHER_CODES, REASONS, UNITS};

/// A letter with a code is short. In a long one, a number is something else.
const LONGEST: usize = 6000;
/// How many lines a code can be away from the word for it.
const NEAR: usize = 2;

struct Candidate {
    code: String,
    line: usize,
    /// It has the line for itself, or it comes right after a word for it.
    is_sure: bool,
    looks_like_year: bool,
}

/// The code in a letter. `None` also when there are two that could be it.
pub fn find(subject: &str, lines: &[String], text: &str) -> Option<String> {
    if text.len() > LONGEST {
        return None;
    }
    let whole = format!("{subject}\n{text}").to_lowercase();
    if !REASONS.iter().any(|it| whole.contains(it)) {
        return None;
    }
    let mut all: Vec<&str> = vec![subject];
    all.extend(lines.iter().map(String::as_str).filter(|it| !it.trim().is_empty()));
    let words: Vec<bool> = all.iter().map(|it| has_word(it)).collect();
    let mut found = Vec::new();
    for (at, line) in all.iter().enumerate() {
        // The subject is near to nothing but itself.
        let first = if at == 0 { 0 } else { at.saturating_sub(NEAR).max(1) };
        let last = if at == 0 { 0 } else { (at + 1).min(all.len() - 1) };
        if words[first..=last].iter().any(|it| *it) {
            candidates(line, at, words[at], &mut found);
        }
    }
    let sure: Vec<&Candidate> = found.iter().filter(|it| it.is_sure).collect();
    let best = if sure.is_empty() {
        found.iter().filter(|it| words[it.line] && !it.looks_like_year).collect()
    } else {
        sure
    };
    let first = best.first()?;
    // `Your code is 123456 or 654321.`
    let is_other =
        |it: &Candidate| it.code != first.code && it.line == first.line && !it.looks_like_year;
    let is_only = best.iter().all(|it| it.code == first.code) && !found.iter().any(is_other);
    is_only.then(|| first.code.clone())
}

/// Whether a line has a word for a code to sign in.
fn has_word(line: &str) -> bool {
    let line = line.to_lowercase();
    if OTHER_CODES.iter().any(|it| line.contains(it)) {
        return false;
    }
    line.split(|it: char| !it.is_alphanumeric())
        .any(|word| CODES.contains(&word) || word.len() > 6 && word.ends_with("code"))
}

fn candidates(line: &str, at: usize, has_word: bool, found: &mut Vec<Candidate>) {
    let words: Vec<&str> = line.split_whitespace().filter(|it| *it != "·").collect();
    // Some letters show every digit in a box of its own.
    let is_digit = |it: &&str| it.len() == 1 && it.as_bytes()[0].is_ascii_digit();
    if (4..=8).contains(&words.len()) && words.iter().all(is_digit) {
        let code = words.concat();
        found.push(Candidate { code, line: at, is_sure: true, looks_like_year: false });
        return;
    }
    let mut place = 0;
    while place < words.len() {
        let word = trimmed(words[place]);
        // `123 456` is one code, but `123 456 789` is none.
        let next = words.get(place + 1).map(|it| trimmed(it)).unwrap_or_default();
        let is_half = |it: &str| it.len() == 3 && it.chars().all(|it| it.is_ascii_digit());
        let is_number = |it: Option<&&str>| {
            it.is_some_and(|it| it.starts_with(|it: char| it.is_ascii_digit() || it == '+'))
        };
        let is_pair = is_half(word) && is_half(next) && words[place].ends_with(word);
        let count = if is_pair { 2 } else { 1 };
        let before = place.checked_sub(1).and_then(|it| words.get(it));
        let after = words.get(place + count);
        let code = if is_pair { Some(format!("{word}{next}")) } else { code(word) };
        let is_part = is_number(before) || is_number(after);
        if let Some(code) = code.filter(|_| !is_part && !is_counted(words[place], before, after)) {
            let is_alone = words.len() == count;
            let follows = has_word && comes_right_after(&words[..place]);
            let year = code.len() == 4 && (code.starts_with("19") || code.starts_with("20"));
            let has_digit = code.chars().any(|it| it.is_ascii_digit());
            let is_sure = is_alone || follows;
            // Letters alone are a code only where the letter says so.
            if has_digit || is_sure {
                found.push(Candidate { code, line: at, is_sure, looks_like_year: year });
            }
        }
        place += count;
    }
}

/// Without the marks of the sentence around it.
fn trimmed(word: &str) -> &str {
    word.trim_matches(|it: char| !it.is_alphanumeric())
}

/// The word as a code, if it can be one: `123456`, `G-123456`, `ABC-123`, `K7P2QX`.
fn code(word: &str) -> Option<String> {
    let is_digits = |it: &str| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit());
    let is_capital = |it: u8| it.is_ascii_uppercase() || it.is_ascii_digit();
    let is_capitals = |it: &str| !it.is_empty() && it.bytes().all(is_capital);
    let has_digit = word.bytes().any(|it| it.is_ascii_digit());
    let is_code = match word.split_once('-') {
        None if is_digits(word) => (4..=8).contains(&word.len()),
        None => (5..=8).contains(&word.len()) && is_capitals(word) && has_digit,
        Some((one, two)) if is_digits(one) && is_digits(two) => {
            // `123-456`, but not `2026-12` or a part of a phone number.
            return (one.len() == 3 && two.len() == 3).then(|| format!("{one}{two}"));
        }
        // The mark of a service is no part of what the person types, but its page takes it too.
        Some((one, two)) => {
            let is_marked = one.len() == 1 && is_digits(two) && (4..=8).contains(&two.len());
            let is_pair = (3..=4).contains(&one.len()) && (3..=4).contains(&two.len());
            is_capitals(one) && is_capitals(two) && (is_marked || is_pair)
        }
    };
    is_code.then(|| word.into())
}

/// Whether the words around a number say that it is a price, an order, a time or the like.
fn is_counted(word: &str, before: Option<&&str>, after: Option<&&str>) -> bool {
    let signs = ['€', '$', '£', '#', '%', '+', '/', '@', '¥', '='];
    let clean = |it: &&str| it.trim_matches([':', '.', ',', '(', ')']).to_lowercase();
    let is_sign =
        |it: Option<&&str>| it.is_some_and(|it| signs.iter().any(|sign| it == &sign.to_string()));
    let known = before.map(clean).is_some_and(|it| COUNTED.contains(&it.as_str()))
        || after.map(clean).is_some_and(|it| UNITS.contains(&it.as_str()));
    let inner = trimmed(word);
    // `1234.56`, `12:30` or `www.shop1234.example`.
    let is_part = inner.contains(['.', ',', ':', '/', '_']);
    word.contains(signs) || is_part || known || is_sign(before) || is_sign(after)
}

/// Whether the last words before a number say that a code comes: `code is`, `Code lautet:`, `código:`.
fn comes_right_after(before: &[&str]) -> bool {
    let Some(word) = before.iter().rposition(|it| has_word(it)) else { return false };
    let between = &before[word + 1..];
    let links = [
        "is",
        "es",
        "est",
        "è",
        "ist",
        "lautet",
        "é",
        "below",
        ":",
        "-",
        "–",
        "=",
        "sign-in",
        "de",
        "para",
        "acceso",
        "verificación",
        "seguridad",
        "vérification",
        "sécurité",
        "di",
        "verifica",
        "accesso",
        "sicurezza",
        "verificação",
        "segurança",
        "verificación:",
        "acceso:",
        "seguridade",
    ];
    between.len() <= 5
        && between.iter().all(|it| {
            let it = it.to_lowercase();
            links.contains(&it.trim_end_matches(':')) || links.contains(&it.as_str())
        })
}

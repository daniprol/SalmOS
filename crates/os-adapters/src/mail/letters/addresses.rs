//! The addresses that a person types: `Ana <ana@a.example>, ben@b.example`.

use os_core::mail::Person;
use os_core::{OsError, tr_with};

use super::clean::{clean_line, cut, is_hidden};

/// The people in a line. The error names the part that is no address.
pub fn read(line: &str) -> Result<Vec<Person>, OsError> {
    let mut people: Vec<Person> = Vec::new();
    for part in split(line) {
        for person in read_part(part.trim())? {
            let is_same = |it: &Person| it.address.eq_ignore_ascii_case(&person.address);
            if !people.iter().any(is_same) {
                people.push(person);
            }
        }
    }
    Ok(people)
}

/// Cuts at commas, semicolons and lines, but not inside of quotes or brackets.
fn split(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut is_quoted, mut is_escaped, mut in_brackets) = (0, false, false, false);
    for (place, letter) in line.char_indices() {
        let ends = matches!(letter, ',' | ';' | '\n' | '\r');
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' if is_quoted => is_escaped = true,
            // A quote that nobody closed is only a letter.
            '"' if is_quoted || line[place + 1..].contains('"') => is_quoted = !is_quoted,
            '<' if !is_quoted => in_brackets = line[place..].contains('>'),
            '>' if !is_quoted => in_brackets = false,
            _ if ends && !is_quoted && !in_brackets => {
                parts.push(&line[start..place]);
                start = place + letter.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&line[start..]);
    parts.retain(|it| !it.trim().is_empty());
    parts
}

fn read_part(part: &str) -> Result<Vec<Person>, OsError> {
    let person =
        |name: &str, address: &str| Person { name: name_of(name), address: address.into() };
    if let Some(inner) = part.strip_suffix('>') {
        let (name, address) = inner.rsplit_once('<').ok_or_else(|| no_address(part))?;
        let address = address.trim();
        ascii(address).ok_or_else(|| no_address(part))?;
        return Ok(vec![person(name, address)]);
    }
    // Some people put only a space between two addresses.
    let words = part.split_whitespace();
    let is_whole = words.clone().all(|it| ascii(it).is_some());
    is_whole.then(|| words.map(|it| person("", it)).collect()).ok_or_else(|| no_address(part))
}

fn no_address(part: &str) -> OsError {
    let part = clean_line(part);
    OsError::Web(tr_with("“{text}” is no address for mail", &[("text", &cut(&part, 80))]))
}

fn name_of(name: &str) -> String {
    let name = clean_line(name);
    let inner = name.strip_prefix('"').and_then(|it| it.strip_suffix('"'));
    let Some(inner) = inner else { return name };
    let mut plain = String::new();
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        plain.extend(if letter == '\\' { letters.next() } else { Some(letter) });
    }
    plain.trim().into()
}

/// The address as servers want it, with the domain in the letters of DNS. `None` when it is no address.
/// The part before the `@` can have foreign letters, which only some servers take (SMTPUTF8).
pub fn ascii(address: &str) -> Option<String> {
    let (local, domain) = address.rsplit_once('@')?;
    let is_part = |it: char| {
        !it.is_whitespace() && !it.is_control() && !is_hidden(it) && !"()<>[]:;@\\,\"".contains(it)
    };
    let is_local = !local.is_empty()
        && local.len() <= 64
        && local.chars().all(is_part)
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..");
    if !is_local || domain.is_empty() || !domain.chars().all(is_part) {
        return None;
    }
    let Ok(url::Host::Domain(domain)) = url::Host::parse(domain) else { return None };
    let is_label = |it: &str| {
        let is_letter = |it: char| it.is_ascii_alphanumeric() || it == '-';
        !it.is_empty()
            && it.len() <= 63
            && it.chars().all(is_letter)
            && !it.starts_with('-')
            && !it.ends_with('-')
    };
    let is_domain = domain.split('.').all(is_label) && domain.len() <= 253;
    (is_domain && (domain.contains('.') || domain == "localhost"))
        .then(|| format!("{local}@{domain}"))
}

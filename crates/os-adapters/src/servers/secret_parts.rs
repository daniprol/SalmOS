//! Finds what is secret in a server that somebody pasted, and what is only an example such as `YOUR_API_KEY`.
//!
//! It is better to hide too much: whoever adds a server knows what they pasted, and others may look at the screen.

use super::saved::{Hole, Value};

/// Parts of names for something secret.
const NAMES: [&str; 9] =
    ["key", "token", "secret", "password", "passwd", "auth", "credential", "cookie", "pat"];
/// How well-known keys begin.
const STARTS: [&str; 10] =
    ["sk-", "sk_", "pk_", "ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-", "ntn_", "glpat-"];

/// Whether a flag, header or variable with this name has a secret.
pub fn is_hidden_name(name: &str) -> bool {
    let name = name.to_lowercase();
    let mut words = name.split(|it: char| !it.is_ascii_alphanumeric());
    words.any(|word| NAMES.iter().any(|it| word == *it || it.len() > 3 && word.contains(it)))
        || name.ends_with("apikey")
}

/// The value of a variable. Those with a harmless name stay readable, because they say what a program will do.
pub fn variable(name: &str, value: &str) -> Value {
    let has = |is: fn(&char) -> bool| value.chars().any(|it| is(&it));
    let is_random = value.len() >= 20
        && has(char::is_ascii_digit)
        && has(char::is_ascii_alphabetic)
        && !has(|it| matches!(it, '/' | '\\' | ' '));
    if is_hidden_name(name) || is_random { whole(name, value) } else { argument(name, value) }
}

/// The value of a secret or a header. All of it counts as secret, but for the word before a token.
pub fn whole(label: &str, value: &str) -> Value {
    let label = label.trim_start_matches('-');
    if let Some(value) = example(label, value) {
        return value;
    }
    let (before, secret) = ["Bearer ", "Basic ", "Token "]
        .iter()
        .find_map(|word| Some((*word, value.strip_prefix(word)?)))
        .unwrap_or(("", value));
    hidden(before, label, Some(secret), "")
}

/// An argument of a program, after the flag `label` if there is one.
pub fn argument(label: &str, word: &str) -> Value {
    // `--key=abc`, and `KEY=abc` for a container.
    if let Some((flag, value)) = word.split_once('=')
        && (flag.starts_with('-') || is_hidden_name(flag) && !flag.contains([':', '/', '?']))
    {
        let value = if is_hidden_name(flag) { whole(flag, value) } else { argument(flag, value) };
        return Value { before: format!("{flag}={}", value.before), ..value };
    }
    let label = label.trim_start_matches('-');
    if let Some(value) = example(label, word) {
        return value;
    }
    // `Authorization: Bearer abc`, as for a program that passes it on.
    if let Some((name, value)) = word.split_once(':')
        && is_hidden_name(name)
        && !name.contains('/')
    {
        let start = value.len() - value.trim_start().len();
        let inner = whole(name, value.trim_start());
        return Value { before: format!("{name}:{}{}", &value[..start], inner.before), ..inner };
    }
    if word.contains("://") {
        return address(word);
    }
    if STARTS.iter().any(|start| word.starts_with(start)) {
        return hidden("", label, Some(word), "");
    }
    Value::plain(word)
}

/// An address, which can have a password before its host or a key at its end.
pub fn address(url: &str) -> Value {
    if let Some(value) = example("", url) {
        return value;
    }
    let start = url.find("://").map_or(0, |place| place + "://".len());
    let host = &url[start..];
    let end = host.find(['/', '?', '#']).unwrap_or(host.len());
    if let Some(at) = host[..end].rfind('@') {
        return hidden(&url[..start], "password", Some(&host[..at]), &host[at..]);
    }
    let Some((path, query)) = url.split_once('?') else { return Value::plain(url) };
    let name = |field: &str| field.split_once('=').map_or("", |(name, _)| name).to_string();
    let Some(first) = query.split('&').find(|field| is_hidden_name(&name(field))) else {
        return Value::plain(url);
    };
    let label = name(first);
    let place = path.len() + 1 + query.find(first).unwrap_or(0) + label.len() + 1;
    // Everything after it is hidden with it, should there be more than one.
    hidden(&url[..place], &label, Some(&url[place..]), "")
}

/// A value that the person has to fill in, such as `Bearer ${API_KEY}`. `None` when it is a real one.
fn example(label: &str, value: &str) -> Option<Value> {
    for (open, close) in [("${", "}"), ("<", ">"), ("{", "}")] {
        let Some(start) = value.find(open) else { continue };
        let inside = &value[start + open.len()..];
        let Some(end) = inside.find(close) else { continue };
        let name = inside[..end].trim_start_matches("input:").trim_start_matches("env:");
        let is_name = |it: char| it.is_alphanumeric() || " _-.".contains(it);
        if name.is_empty() || !name.chars().all(is_name) {
            continue;
        }
        let after = &inside[end + close.len()..];
        let label = if label.is_empty() { name } else { label };
        return Some(hidden(&value[..start], label, None, after));
    }
    let (before, rest) = value.strip_prefix("Bearer ").map_or(("", value), |it| ("Bearer ", it));
    let lower = rest.to_lowercase();
    let is_example = lower.is_empty()
        || ["your-", "your_", "yourapi", "/path/to", "/users/username", "c:\\path\\to"]
            .iter()
            .any(|it| lower.starts_with(it))
        || lower.contains("your_") && !lower.contains('/')
        || lower.contains("...")
        || lower.starts_with("xxx");
    // An argument can be empty on purpose, but not one that has a name.
    if !is_example || rest.is_empty() && label.is_empty() {
        return None;
    }
    let label = if label.is_empty() { rest } else { label };
    Some(hidden(before, label, None, ""))
}

fn hidden(before: &str, label: &str, secret: Option<&str>, after: &str) -> Value {
    let hole = Hole { label: label.into(), key: String::new(), secret: secret.map(String::from) };
    Value { before: before.into(), hole: Some(hole), after: after.into() }
}

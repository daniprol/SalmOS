//! `Re:` and `Fwd:` in front of a subject, as programs in many languages write them.

/// Programs of all languages of SalmOS, and the most common others.
const ANSWERS: [&str; 11] =
    ["re", "aw", "antw", "sv", "vs", "res", "ref", "rif", "réf", "odp", "r"];
const FORWARDS: [&str; 11] =
    ["fwd", "fw", "wg", "rv", "tr", "enc", "i", "reenv", "vl", "vb", "doorst"];

/// The mark at the start of a subject in small letters, and what comes after it.
fn mark(subject: &str) -> Option<(String, &str)> {
    let (mark, rest) = subject.trim_start().split_once([':', '：'])?;
    // `Re[2]:` counts the answers.
    let name = mark.split(['[', '(']).next().unwrap_or_default().trim();
    // One letter is a mark only in the way of Outlook, and otherwise can be the start of a title.
    let is_outlook =
        name.chars().count() > 1 || name.starts_with(char::is_uppercase) && rest.starts_with(' ');
    let is_short = name.chars().count() <= 6 && !name.contains(char::is_whitespace);
    (is_short && is_outlook).then(|| (name.to_lowercase(), rest.trim_start()))
}

fn is_one_of(subject: &str, marks: &[&str]) -> bool {
    mark(subject).is_some_and(|(name, _)| marks.contains(&name.as_str()))
}

pub fn is_forward(subject: &str) -> bool {
    is_one_of(subject, &FORWARDS)
}

pub fn is_answer(subject: &str) -> bool {
    is_one_of(subject, &ANSWERS)
}

/// The subject of an answer, with one mark however many it had.
pub fn answer(subject: &str) -> String {
    format!("Re: {}", without(subject, &ANSWERS)).trim_end().into()
}

pub fn forward(subject: &str) -> String {
    format!("Fwd: {}", without(subject, &FORWARDS)).trim_end().into()
}

fn without<'a>(subject: &'a str, marks: &[&str]) -> &'a str {
    let mut rest = subject.trim();
    while let Some((name, after)) = mark(rest) {
        if !marks.contains(&name.as_str()) {
            break;
        }
        rest = after;
    }
    rest
}

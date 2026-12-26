//! The parts of a letter in plain text: its paragraphs, lists and links, and what the `>` marks as older.

use os_core::mail::LetterPart;

use super::clean::{clean_text, is_turn};
use super::flow::{code, words};

/// How long the lines are that a program broke, and not the person.
const BROKEN: std::ops::RangeInclusive<usize> = 50..=100;
/// Programs break lines before this length.
const WIDTH: usize = 72;
const DEEPEST_QUOTE: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wrap {
    /// Lines end where they end, but maybe a program broke them.
    Fixed,
    /// A space at the end of a line says that it goes on (`format=flowed`). `delete` takes it away then.
    Flowed { delete: bool },
}

struct Line {
    quotes: usize,
    text: String,
    /// It goes on in the next line.
    goes_on: bool,
}

pub fn parts(text: &str, wrap: Wrap) -> Vec<LetterPart> {
    let text = clean_text(text);
    let lines: Vec<Line> = join_flowed(text.split('\n').map(|it| read_line(it, wrap)), wrap);
    quoted(&lines, 0)
}

fn read_line(line: &str, wrap: Wrap) -> Line {
    // Marks for the direction can be in front of everything.
    let inner = line.trim_start_matches(is_turn);
    let (mut quotes, mut rest) = (0, if inner.starts_with('>') { inner } else { line });
    while let Some(after) = rest.strip_prefix('>') {
        quotes += 1;
        // Some programs write `> > `.
        rest = match after.strip_prefix(' ') {
            Some(inner) if inner.starts_with('>') => inner,
            _ => after,
        };
    }
    if quotes > 0 || wrap != Wrap::Fixed {
        rest = rest.strip_prefix(' ').unwrap_or(rest);
    }
    if rest.trim_matches(is_turn).is_empty() {
        rest = "";
    }
    let goes_on = wrap != Wrap::Fixed && rest.ends_with(' ') && rest != "-- ";
    Line { quotes: quotes.min(DEEPEST_QUOTE), text: rest.into(), goes_on }
}

fn join_flowed(lines: impl Iterator<Item = Line>, wrap: Wrap) -> Vec<Line> {
    let mut joined: Vec<Line> = Vec::new();
    for line in lines {
        match joined.last_mut() {
            Some(last) if last.goes_on && last.quotes == line.quotes => {
                if wrap == (Wrap::Flowed { delete: true }) {
                    last.text.pop();
                }
                last.text += &line.text;
                last.goes_on = line.goes_on;
            }
            _ => joined.push(line),
        }
    }
    joined
}

/// The parts of lines that are all quoted at least `depth` times.
fn quoted(lines: &[Line], depth: usize) -> Vec<LetterPart> {
    let mut parts = Vec::new();
    for lines in lines.chunk_by(|a, b| (a.quotes > depth) == (b.quotes > depth)) {
        if lines[0].quotes > depth {
            let inner = quoted(lines, depth + 1);
            if !inner.is_empty() {
                parts.push(LetterPart::Quote { parts: inner });
            }
        } else {
            let lines: Vec<&str> = lines.iter().map(|it| it.text.trim_end()).collect();
            paragraphs(&lines, &mut parts);
        }
    }
    parts
}

fn paragraphs(lines: &[&str], parts: &mut Vec<LetterPart>) {
    let mut rest = lines;
    while let Some((first, after)) = rest.split_first() {
        if first.trim().is_empty() {
            rest = after;
            continue;
        }
        if first.trim_start().starts_with("```")
            && let Some(end) = after.iter().position(|it| it.trim() == "```")
        {
            parts.extend(code(&after[..end].join("\n")));
            rest = &after[end + 1..];
            continue;
        }
        if is_rule(first) {
            if !parts.is_empty() {
                parts.push(LetterPart::Line);
            }
            rest = after;
            continue;
        }
        let ends = |it: &&str| it.trim().is_empty() || is_rule(it) || it.trim().starts_with("```");
        let count = after.iter().position(ends).map_or(rest.len(), |it| it + 1);
        block(&rest[..count], parts);
        rest = &rest[count..];
    }
}

/// `--` before a name, or a line that somebody drew.
fn is_rule(line: &str) -> bool {
    let line = line.trim_matches(|it: char| it.is_whitespace() || is_turn(it));
    let first = line.chars().next().filter(|it| matches!(it, '-' | '_' | '=' | '*' | '─' | '—'));
    let count = line.chars().count();
    first.is_some_and(|first| line.chars().all(|it| it == first))
        && (count >= 3 || line == "--" || line == "—" && count == 1)
}

/// Lines without an empty one between them.
fn block(lines: &[&str], parts: &mut Vec<LetterPart>) {
    let marks: Vec<Option<(usize, &str, &str)>> = lines.iter().map(|it| mark(it)).collect();
    let is_number = |it: &str| it.starts_with(|it: char| it.is_ascii_digit());
    let numbers = marks.iter().flatten().filter(|(_, it, _)| is_number(it)).count();
    let others = marks.iter().flatten().count() - numbers;
    // A single line with `-` can be a name below a letter, and one with a number can be a date.
    let is_item = |at: usize| {
        marks.get(at).copied().flatten().is_some_and(|(_, mark, _)| {
            let same = if is_number(mark) { numbers } else { others };
            same > 1 || matches!(mark, "•" | "1." | "1)")
        })
    };
    let mut at = 0;
    while at < lines.len() {
        let item = marks[at].filter(|_| is_item(at));
        let mut text = item.map_or(lines[at], |(_, _, text)| text).trim().to_string();
        let mut last = lines[at];
        at += 1;
        while at < lines.len() && !is_item(at) {
            let line = lines[at].trim();
            let is_inside = item.is_some() && lines[at].starts_with([' ', '\t']);
            text.push(if is_inside || is_broken(last, line) { ' ' } else { '\n' });
            text += line;
            last = lines[at];
            at += 1;
        }
        if text.trim().is_empty() {
            continue;
        }
        parts.push(match item {
            Some((depth, mark, _)) => {
                let mark = if mark == "-" { "•" } else { mark };
                LetterPart::Item { depth, mark: mark.into(), words: words(&text, false) }
            }
            None => LetterPart::Paragraph { words: words(&text, false) },
        });
    }
}

/// Whether a program broke the line, because the next word had no place in it.
fn is_broken(line: &str, next: &str) -> bool {
    let length = line.chars().count();
    let word = next.split_whitespace().next().map_or(0, |it| it.chars().count());
    BROKEN.contains(&length) && length + 1 + word > WIDTH
}

/// The mark at the start of a line of a list: how deep it is, the mark, and what comes after it.
fn mark(line: &str) -> Option<(usize, &str, &str)> {
    let text = line.trim_start();
    let depth = (line.len() - text.len()) / 2;
    let text = text.trim_start_matches(is_turn);
    let depth = depth.min(5);
    let (first, rest) = text.split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    match first {
        "•" | "·" | "◦" | "▪" | "‣" => Some((depth, "•", rest)),
        "-" | "*" | "–" => Some((depth, "-", rest)),
        _ => {
            let number = first.strip_suffix(['.', ')'])?;
            let is_number =
                (1..=3).contains(&number.len()) && number.chars().all(|it| it.is_ascii_digit());
            is_number.then_some((depth, first, rest))
        }
    }
}

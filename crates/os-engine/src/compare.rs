//! What is different between two texts, for a person to read. The agent's question before it
//! overwrites a file shows it, and so does a step in the history.

use std::ops::Range;
use std::time::Duration;

use os_core::document::text_of;
use os_core::{Change, ChangeKind, DiffKind, DiffLine, Step, tr, tr_with};
use serde_json::Value;
use similar::{DiffTag, TextDiff};

use crate::effects::Workspace;
use crate::history::TOOK_BACK;

/// How many lines without a change are shown around the ones with a change.
const AROUND: usize = 3;
/// Nobody reads more.
const MAX_LINES: usize = 1000;
/// A command can change thousands.
const MAX_FILES: usize = 100;
const MAX_LETTERS: usize = 500;
/// After this the comparison gets rougher, but not wrong. Only huge texts take that long.
const TIME_LIMIT: Duration = Duration::from_millis(300);

/// Two versions of something that has a name, such as a file.
struct Versions {
    name: String,
    before: String,
    after: String,
    /// Why there is nothing to compare.
    note: &'static str,
}

/// The lines that differ, and a few around them. Empty when the texts are the same.
pub fn compare(before: &str, after: &str) -> Vec<DiffLine> {
    if before == after {
        return Vec::new();
    }
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let diff = TextDiff::configure().timeout(TIME_LIMIT).diff_slices(&old, &new);
    let mut lines = Vec::new();
    // How far the new text is shown.
    let mut shown = 0;
    for part in diff.grouped_ops(AROUND) {
        for op in part {
            let (tag, old_range, new_range) = op.as_tag_tuple();
            skip(&mut lines, &new, shown..new_range.start);
            shown = new_range.end;
            match tag {
                DiffTag::Equal => add(&mut lines, DiffKind::Same, &new, new_range),
                _ => {
                    add(&mut lines, DiffKind::Removed, &old, old_range);
                    add(&mut lines, DiffKind::Added, &new, new_range);
                }
            }
        }
    }
    if lines.is_empty() {
        return vec![line(
            DiffKind::Skipped,
            tr("Only the ends of the lines are different").into(),
        )];
    }
    skip(&mut lines, &new, shown..new.len());
    lines
}

/// Everything that a part of the history changed. What it changed twice is compared once, from
/// the first version to the last.
pub fn compare_changes(changes: &[Change], workspace: &Workspace) -> Vec<DiffLine> {
    let mut all: Vec<Versions> = Vec::new();
    for new in changes.iter().flat_map(|change| versions_of(change, workspace)) {
        match all.iter_mut().find(|known| known.name == new.name) {
            Some(known) => (known.after, known.note) = (new.after, new.note),
            None => all.push(new),
        }
    }
    let lines = all.iter().flat_map(|versions| {
        let lines = match versions.note {
            "" => compare(&versions.before, &versions.after),
            note => vec![line(DiffKind::Skipped, note.into())],
        };
        let name = (!lines.is_empty()).then(|| line(DiffKind::File, versions.name.clone()));
        name.into_iter().chain(lines)
    });
    shorten(lines.collect())
}

/// Whether [`compare_changes`] can say something about it.
pub fn has_text(change: &Change) -> bool {
    match &change.kind {
        ChangeKind::FileWritten { .. } | ChangeKind::Edited { .. } | ChangeKind::App { .. } => true,
        ChangeKind::FilesChanged { files, missed, .. } => !files.is_empty() || !missed.is_empty(),
        ChangeKind::WindowOpened { window, .. } => window.source.is_some(),
        // Also when the person took something back, because no run did that.
        _ => false,
    }
}

/// Leaves out what is too much to read, and says so.
pub fn shorten(mut lines: Vec<DiffLine>) -> Vec<DiffLine> {
    if lines.len() > MAX_LINES {
        let more =
            tr_with("{count} more lines are not shown", &[("count", &(lines.len() - MAX_LINES))]);
        lines.truncate(MAX_LINES);
        lines.push(line(DiffKind::Skipped, more));
    }
    for line in &mut lines {
        if let Some((end, _)) = line.text.char_indices().nth(MAX_LETTERS) {
            let more = line.text[end..].chars().count();
            line.text.truncate(end);
            line.text += &tr_with("… ({more} more letters)", &[("more", &more)]);
        }
    }
    lines
}

/// A line with the name of a file, or one that stands for others.
pub fn line(kind: DiffKind, text: String) -> DiffLine {
    DiffLine { kind, text, number: None }
}

/// Leaves out lines without a change. A single one is shown, because it takes no more room.
fn skip(lines: &mut Vec<DiffLine>, text: &[&str], range: Range<usize>) {
    match range.len() {
        0 => {}
        1 => add(lines, DiffKind::Same, text, range),
        count => lines.push(line(
            DiffKind::Skipped,
            tr_with("{count} unchanged lines", &[("count", &count)]),
        )),
    }
}

fn add(lines: &mut Vec<DiffLine>, kind: DiffKind, text: &[&str], range: Range<usize>) {
    for index in range {
        let number = u32::try_from(index + 1).ok();
        lines.push(DiffLine { kind, text: text[index].into(), number });
    }
}

fn versions_of(change: &Change, workspace: &Workspace) -> Vec<Versions> {
    let label = change.label.strip_prefix(tr(TOOK_BACK)).unwrap_or(&change.label);
    let title = label.split_once(": ").map_or(&*change.window_id, |(title, _)| title);
    versions(&change.kind, title, workspace)
}

/// The texts in one change. Nothing for a change that has none, such as a window that moved.
fn versions(kind: &ChangeKind, title: &str, workspace: &Workspace) -> Vec<Versions> {
    let of =
        |name: String, before: String, after: String| Versions { name, before, after, note: "" };
    match kind {
        ChangeKind::FileWritten { path, before, after, .. } => {
            vec![of(path.clone(), before.clone().unwrap_or_default(), after.clone())]
        }
        // Usually these are a change of the whole file by now, see `Runtime::with_whole_texts`.
        ChangeKind::Edited { path, steps, .. } => {
            let texts =
                steps.iter().map(|Step::Lines { old, new, .. }| (text_of(old), text_of(new)));
            let (before, after): (Vec<String>, Vec<String>) = texts.unzip();
            vec![of(path.clone(), before.join("\n"), after.join("\n"))]
        }
        ChangeKind::FilesChanged { files, missed, .. } => {
            let compared = files.iter().take(MAX_FILES).map(|file| {
                let text = |version: &Option<_>| workspace.text_of(&file.path, version.as_ref());
                match (text(&file.before), text(&file.after)) {
                    (Some(before), Some(after)) => of(file.path.clone(), before, after),
                    _ => Versions {
                        note: tr("This is not a text, or it has changed again"),
                        ..of(file.path.clone(), String::new(), String::new())
                    },
                }
            });
            let missed = missed.iter().map(|path| Versions {
                note: tr("Changed. It was too large for a copy"),
                ..of(path.clone(), String::new(), String::new())
            });
            compared.chain(missed).collect()
        }
        ChangeKind::App { before, after } => {
            vec![
                of(
                    tr_with("{title}, code", &[("title", &title)]),
                    before.patches.join("\n"),
                    after.patches.join("\n"),
                ),
                of(
                    tr_with("{title}, data", &[("title", &title)]),
                    in_lines(&before.model),
                    in_lines(&after.model),
                ),
            ]
        }
        ChangeKind::WindowOpened { window, .. } => {
            let source = window.source.clone().unwrap_or_default();
            vec![of(format!("{}, code", window.id), String::new(), source)]
        }
        ChangeKind::Reverted { change, .. } => {
            let mut taken_back = versions(change, title, workspace);
            for it in &mut taken_back {
                std::mem::swap(&mut it.before, &mut it.after);
            }
            taken_back
        }
        _ => Vec::new(),
    }
}

/// The data of an app with a line for each value, and for each line of a longer text.
fn in_lines(data: &Value) -> String {
    let mut text = String::new();
    if let Value::Object(fields) = data {
        fields
            .iter()
            .for_each(|(name, value)| write_value(&mut text, 0, &format!("{name}:"), value));
    }
    text
}

fn write_value(text: &mut String, depth: usize, name: &str, value: &Value) {
    let mut write = |depth: usize, line: &str| {
        text.push_str(&"  ".repeat(depth));
        text.push_str(line);
        text.push('\n');
    };
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            write(depth, name);
            for (name, value) in fields {
                write_value(text, depth + 1, &format!("{name}:"), value);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            write(depth, name);
            items.iter().for_each(|item| write_value(text, depth + 1, "-", item));
        }
        Value::String(words) if words.contains('\n') => {
            write(depth, name);
            words.lines().for_each(|line| write(depth + 1, line));
        }
        Value::String(words) => write(depth, &format!("{name} {words}")),
        other => write(depth, &format!("{name} {other}")),
    }
}

#[cfg(test)]
mod tests;

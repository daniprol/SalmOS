//! What the person just did by hand in a window, from the history: which lines of its file they changed, and what
//! they changed in the model of its app. It goes along with each request about the window, so that "do the same with
//! the others" means something. No app has to do anything for it.
//!
//! Only the person's own work counts. What an agent, a guest or a timer did, and what the person took back, is
//! left out. An app such as Mail keeps nothing in the history, so there is nothing to tell about it.

use std::collections::BTreeSet;

use os_core::diff::same_ends;
use os_core::document::text_of;
use os_core::{Change, ChangeKind, JustDid, Line, Step};
use serde_json::{Map, Value};

use super::cut;
use crate::documents::plain;
use crate::effects::changed_paths;
use crate::permissions::paths::is_private;
use crate::runtime::Runtime;

/// What is longer ago, or before a pause as long as this, is another job.
const RECENT_MS: u64 = 60 * 60 * 1000;
/// How many of the latest changes are looked at.
const MOST_CHANGES: usize = 300;
/// How much of it a model gets. The latest counts most.
const MOST: usize = 12;
const MOST_BYTES: usize = 5_000;
const MAX_TEXT: usize = 600;

impl Runtime {
    /// Oldest first.
    pub(super) fn just_did(&self, window_id: &str) -> Vec<JustDid> {
        let changes = self.lately_in(window_id);
        let files: BTreeSet<&str> = changes.iter().filter_map(|it| edited(it)).collect();
        // Several files are rare, so their order among each other doesn't matter.
        let mut done: Vec<JustDid> =
            files.into_iter().flat_map(|path| in_file(path, &changes)).collect();
        // The model of an app that shows a file says only how it is shown.
        let is_all = !done.is_empty();
        for change in changes.iter().filter(|it| is_by_hand(it) && !is_all) {
            if let ChangeKind::App { before, after } = &change.kind {
                let mut now = Vec::new();
                compare("", &before.model, &after.model, &mut now);
                now.into_iter().for_each(|it| join(&mut done, it));
            }
        }
        done.retain(|it| it.before != it.after);
        let mut room = MOST_BYTES;
        let mut latest: Vec<JustDid> = Vec::new();
        for mut it in done.into_iter().rev().take(MOST) {
            (it.before, it.after) = (cut(&it.before, MAX_TEXT), cut(&it.after, MAX_TEXT));
            let size = it.at.len() + it.before.len() + it.after.len();
            let Some(rest) = room.checked_sub(size) else { break };
            room = rest;
            latest.insert(0, it);
        }
        latest
    }

    /// Whether the latest change in the window is the person's and one that could go on: something in a list, or a
    /// line of a text. Asked for after each message, so it looks at one change only.
    pub(super) fn can_go_on(&self, window_id: &str) -> bool {
        if self.private_in(window_id).is_some() || self.is_trial(window_id) {
            return false;
        }
        let changes = self.changes_in(window_id);
        let Some(change) = changes.first().filter(|it| is_by_hand(it)) else { return false };
        if (self.clock)() > change.at_ms + RECENT_MS {
            return false;
        }
        match &change.kind {
            ChangeKind::Edited { steps, .. } => {
                steps.iter().any(|Step::Lines { old, new, .. }| {
                    let mut lines = old.iter().chain(new);
                    lines.any(|line| line.text.chars().any(char::is_alphanumeric))
                })
            }
            ChangeKind::App { before, after } => {
                let mut now = Vec::new();
                compare("", &before.model, &after.model, &mut now);
                now.iter().any(|it| it.at.contains(['[', ',']))
            }
            _ => false,
        }
    }

    /// The file that the person changed last in the window. `None` when that was something in its model.
    pub(super) fn file_changed_in(&self, window_id: &str) -> Option<String> {
        let latest = self.lately_in(window_id).into_iter().rfind(|it| is_by_hand(it));
        latest.and_then(edited).map(String::from)
    }

    /// When the first of the changes began that belong together, as the number of its event.
    pub(super) fn began_in(&self, window_id: &str) -> Option<u64> {
        self.lately_in(window_id).iter().find(|it| is_by_hand(it)).map(|change| change.seq)
    }

    /// The changes in the window that belong together, oldest first.
    fn lately_in(&self, window_id: &str) -> Vec<&Change> {
        let mut before = (self.clock)();
        let mut lately = Vec::new();
        for change in self.changes_in(window_id) {
            if change.at_ms + RECENT_MS < before {
                break;
            }
            before = change.at_ms;
            lately.push(change);
        }
        lately.reverse();
        lately
    }

    /// All changes of its model and its files, by anybody, latest first.
    fn changes_in(&self, window_id: &str) -> Vec<&Change> {
        let window = self.main_of(window_id).unwrap_or_else(|| window_id.into());
        let end = self.history.position();
        let changes = self.history.part(end.saturating_sub(MOST_CHANGES)..end);
        // Before a change of another kind, such as a file that was written as a whole, the lines had other numbers.
        let mut unknown: BTreeSet<&str> = BTreeSet::new();
        let mut found = Vec::new();
        for change in changes.iter().rev() {
            let is_here = match &change.kind {
                ChangeKind::App { .. } => change.window_id == window,
                ChangeKind::Edited { path, .. } => {
                    !is_private(path)
                        && !unknown.contains(path.as_str())
                        && self.documents.has_open(&window, &plain(path))
                }
                kind => {
                    unknown.extend(changed_paths(kind).into_iter().map(String::as_str));
                    false
                }
            };
            if is_here {
                found.push(change);
            }
        }
        found
    }
}

fn is_by_hand(change: &Change) -> bool {
    change.actor.is_owner() && change.run.is_none()
}

fn edited(change: &Change) -> Option<&str> {
    if let ChangeKind::Edited { path, .. } = &change.kind { Some(path) } else { None }
}

/// A part of a file, as it came to be.
enum Part {
    /// Lines that the person left alone, or that somebody else wrote.
    Others(usize),
    /// A line that the person wrote.
    New(String),
    /// A line that was there before the person came.
    Gone(String),
}

/// What the person changed in one file, from all steps in it. Changes on the way, such as each word of a line, are
/// not told, and the lines have the numbers that they have now.
fn in_file(path: &str, changes: &[&Change]) -> Vec<JustDid> {
    // Nobody has to know how long the file is.
    let mut parts = vec![Part::Others(usize::MAX / 2)];
    for change in changes.iter().filter(|it| edited(it) == Some(path)) {
        let ChangeKind::Edited { steps, .. } = &change.kind else { continue };
        steps.iter().for_each(|step| follow(&mut parts, step, is_by_hand(change)));
    }
    let mut done = Vec::new();
    let (mut line, mut before, mut after) = (0, Vec::new(), Vec::new());
    for part in parts {
        match part {
            Part::Gone(text) => before.push(text),
            Part::New(text) => after.push(text),
            Part::Others(count) => {
                done.extend(told(path, line, std::mem::take(&mut before), &after));
                line += std::mem::take(&mut after).len() + count;
            }
        }
    }
    done
}

fn told(path: &str, line: usize, before: Vec<String>, after: &[String]) -> Option<JustDid> {
    let (start, end) = same_ends(&before, after, |a, b| a == b);
    let (before, after) = (&before[start..before.len() - end], &after[start..after.len() - end]);
    if before.is_empty() && after.is_empty() {
        return None;
    }
    let (first, last) = (line + start + 1, line + start + after.len());
    let at = if last > first {
        format!("{path}, lines {first} to {last}")
    } else {
        format!("{path}, line {first}")
    };
    Some(JustDid { at, before: before.join("\n"), after: after.join("\n") })
}

/// Does a step with the parts.
fn follow(parts: &mut Vec<Part>, Step::Lines { at, old, new }: &Step, by_hand: bool) {
    let from = place_of(parts, *at);
    let to = place_of(parts, at + old.len());
    let mut words = old.iter().map(Line::in_words);
    let mut now = Vec::new();
    for part in parts.drain(from..to) {
        match part {
            Part::Gone(_) => now.push(part),
            Part::New(_) => {
                words.next();
            }
            Part::Others(count) => {
                let gone = words.by_ref().take(count).map(Part::Gone);
                now.extend(gone.filter(|_| by_hand));
            }
        }
    }
    if by_hand {
        now.extend(new.iter().map(|line| Part::New(line.in_words())));
    } else if !new.is_empty() {
        now.push(Part::Others(new.len()));
    }
    parts.splice(from..from, now);
}

/// The index of the part that begins at a line, after cutting one in two if necessary.
fn place_of(parts: &mut Vec<Part>, line: usize) -> usize {
    let mut left = line;
    for index in 0..parts.len() {
        if left == 0 {
            return index;
        }
        match &mut parts[index] {
            Part::Gone(_) => {}
            Part::New(_) => left -= 1,
            Part::Others(count) if *count <= left => left -= *count,
            Part::Others(count) => {
                let rest = *count - left;
                *count = left;
                parts.insert(index + 1, Part::Others(rest));
                return index + 1;
            }
        }
    }
    parts.len()
}

/// Finds what is different in a model. `at` is the way to it, such as `tasks[3].text`, with rows from 1 as a person
/// and Lua count them.
fn compare(at: &str, before: &Value, after: &Value, found: &mut Vec<JustDid>) {
    match (before, after) {
        _ if before == after => {}
        (Value::Object(old), Value::Object(new)) => {
            let nothing = Value::Null;
            let gone = old.keys().filter(|name| !new.contains_key(*name));
            for name in new.keys().chain(gone) {
                let at = if at.is_empty() { name.clone() } else { format!("{at}.{name}") };
                let value = |fields: &Map<_, _>| fields.get(name).unwrap_or(&nothing).clone();
                compare(&at, &value(old), &value(new), found);
            }
        }
        (Value::Array(old), Value::Array(new)) => {
            let (start, end) = same_ends(old, new, |a, b| a == b);
            let (was, is) = (&old[start..old.len() - end], &new[start..new.len() - end]);
            if was.len() == is.len() {
                for (index, (old, new)) in was.iter().zip(is).enumerate() {
                    compare(&format!("{at}[{}]", start + index + 1), old, new, found);
                }
            } else {
                let words = |rows: &[Value]| rows.iter().map(words).collect::<Vec<_>>().join("\n");
                let (at, before, after) = (format!("{at}[{}]", start + 1), words(was), words(is));
                found.push(JustDid { at, before, after });
            }
        }
        (Value::String(old), Value::String(new)) if old.contains('\n') || new.contains('\n') => {
            let lines = |text: &str| text.split('\n').map(Line::from).collect::<Vec<_>>();
            if let Some(Step::Lines { at: line, old, new }) =
                Step::between(&lines(old), &lines(new))
            {
                let at = format!("{at}, line {}", line + 1);
                found.push(JustDid { at, before: text_of(&old), after: text_of(&new) });
            }
        }
        _ => found.push(JustDid { at: at.into(), before: words(before), after: words(after) }),
    }
}

pub(super) fn words(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        _ => value.to_string(),
    }
}

/// Adds something to what was done. A text that goes on where an earlier one stopped is the same work.
fn join(done: &mut Vec<JustDid>, next: JustDid) {
    let is_before = |it: &&mut JustDid| it.at == next.at && it.after == next.before;
    match done.iter_mut().rev().find(is_before).filter(|_| !next.before.is_empty()) {
        Some(last) => last.after = next.after,
        None => done.push(next),
    }
}

#[cfg(test)]
#[path = "tests/just_did.rs"]
mod tests;

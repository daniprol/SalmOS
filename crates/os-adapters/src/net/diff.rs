//! Finds what changed between two JSON values. [`apply`] makes the same change in a copy somewhere else.
//!
//! - [`diff`]: as small as possible, down to the letters of a text and the lines of a list that scrolled.
//! - [`simple_diff`]: only with what viewers with SalmOS 0.6.0 and older know. They get a changed text as a whole.

mod simple;
#[cfg(test)]
mod tests;

use os_core::PatchOp;
use os_core::diff::same_ends;
pub use os_core::remote::apply;
use serde_json::{Map, Value};

pub use simple::simple_diff;

/// A shorter text goes as a whole.
const LONG_TEXT: usize = 48;
/// About what the path and the names of the fields of one change need.
const COST: usize = 40;
/// How many places are tried to find where the lines of a list went.
const MOST_TRIES: usize = 64;

/// Finds the changes between two values at a path.
type Find = dyn Fn(&mut String, &Value, &Value, &mut Vec<PatchOp>);

/// The changes that turn `old` into `new`. Empty when they are equal.
pub fn diff(old: &Value, new: &Value) -> Vec<PatchOp> {
    let mut ops = Vec::new();
    diff_value(&mut String::new(), old, new, &mut ops);
    ops
}

fn diff_value(path: &mut String, old: &Value, new: &Value, ops: &mut Vec<PatchOp>) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            diff_object(path, old, new, ops, &diff_value);
        }
        (Value::Array(old), Value::Array(new)) => diff_list(path, old, new, ops),
        _ if old == new => {}
        (Value::String(old), Value::String(new)) if is_long(old, new) => {
            ops.push(diff_text(path, old, new));
        }
        _ => ops.push(set(path, new)),
    }
}

/// `inner` finds the changes in the value of a field.
fn diff_object(
    path: &mut String,
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    ops: &mut Vec<PatchOp>,
    inner: &Find,
) {
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        inside(path, key, |path| ops.push(PatchOp::Remove { path: path.clone() }));
    }
    for (key, value) in new {
        inside(path, key, |path| match old.get(key) {
            Some(before) => inner(path, before, value, ops),
            None => ops.push(set(path, value)),
        });
    }
}

fn is_long(old: &str, new: &str) -> bool {
    old.len().min(new.len()) >= LONG_TEXT
}

fn diff_text(path: &str, old: &str, new: &str) -> PatchOp {
    let (mut start, mut end) = same_ends(old.as_bytes(), new.as_bytes(), |a, b| a == b);
    let is_between = |at_old, at_new| old.is_char_boundary(at_old) && new.is_char_boundary(at_new);
    while !is_between(start, start) {
        start -= 1;
    }
    while !is_between(old.len() - end, new.len() - end) {
        end -= 1;
    }
    let add = &new[start..new.len() - end];
    if add.len() + COST > new.len() {
        return PatchOp::Set { path: path.into(), value: new.into() };
    }
    PatchOp::Edit { path: path.into(), at: start, remove: old.len() - end - start, add: add.into() }
}

/// What is the same at both ends stays. In the rest, the list may have scrolled. If not, the widgets that are still the
/// same ones are compared, and what is between them is replaced.
fn diff_list(path: &mut String, old: &[Value], new: &[Value], ops: &mut Vec<PatchOp>) {
    let (start, end) = same_ends(old, new, |a, b| a == b);
    let old = &old[start..old.len() - end];
    let new = &new[start..new.len() - end];
    if old.is_empty() && new.is_empty() {
        return;
    }
    if let Some((from, to, count)) = moved(old, new) {
        // First behind the lines that stay, so that they are still where they were.
        splice(path, start + from + count, old.len() - from - count, &new[to + count..], ops);
        splice(path, start, from, &new[..to], ops);
        return;
    }
    let (front, back) = same_ends(old, new, is_same_thing);
    let mut pair = |old_at: usize, new_at: usize| {
        inside(path, &(start + old_at).to_string(), |path| {
            let before = ops.len();
            diff_value(path, &old[old_at], &new[new_at], ops);
            let cost: usize = ops[before..].iter().map(cost_of).sum();
            if cost > size(&new[new_at]) + COST {
                ops.truncate(before);
                ops.push(set(path, &new[new_at]));
            }
        });
    };
    (0..front).for_each(|at| pair(at, at));
    (0..back).for_each(|at| pair(old.len() - back + at, new.len() - back + at));
    splice(path, start + front, old.len() - front - back, &new[front..new.len() - back], ops);
}

/// Whether it is worth looking for what changed in it.
fn is_same_thing(old: &Value, new: &Value) -> bool {
    match (old, new) {
        (Value::Object(_), Value::Object(_)) => {
            old["type"] == new["type"] && old["id"] == new["id"]
        }
        (Value::Array(old), Value::Array(new)) => old.len() == new.len(),
        (Value::String(old), Value::String(new)) => is_long(old, new),
        _ => old == new,
    }
}

/// Many items that are in another place now, as in a list that scrolled: where they were, where they are, and how many.
fn moved(old: &[Value], new: &[Value]) -> Option<(usize, usize, usize)> {
    let run = |from: usize, to: usize| {
        old[from..].iter().zip(&new[to..]).take_while(|(before, after)| before == after).count()
    };
    let (first_old, first_new) = (old.first()?, new.first()?);
    let up = (0..old.len()).filter(|at| old[*at] == *first_new).take(MOST_TRIES);
    let down = (0..new.len()).filter(|at| new[*at] == *first_old).take(MOST_TRIES);
    let found = up.map(|from| (from, 0)).chain(down.map(|to| (0, to)));
    let (from, to, count) =
        found.map(|(from, to)| (from, to, run(from, to))).max_by_key(|(_, _, count)| *count)?;
    (count * 2 >= old.len().min(new.len())).then_some((from, to, count))
}

fn splice(path: &str, at: usize, remove: usize, add: &[Value], ops: &mut Vec<PatchOp>) {
    if remove > 0 || !add.is_empty() {
        ops.push(PatchOp::Splice { path: path.into(), at, remove, add: add.into() });
    }
}

fn cost_of(op: &PatchOp) -> usize {
    COST + match op {
        PatchOp::Set { value, .. } => size(value),
        PatchOp::Remove { .. } => 0,
        PatchOp::Edit { add, .. } => add.len(),
        PatchOp::Splice { add, .. } => add.iter().map(size).sum(),
    }
}

/// About how long it is as text.
fn size(value: &Value) -> usize {
    match value {
        Value::String(text) => text.len() + 3,
        Value::Array(items) => 2 + items.iter().map(size).sum::<usize>(),
        Value::Object(fields) => {
            2 + fields.iter().map(|(key, value)| key.len() + 4 + size(value)).sum::<usize>()
        }
        _ => 5,
    }
}

fn set(path: &str, value: &Value) -> PatchOp {
    PatchOp::Set { path: path.to_string(), value: value.clone() }
}

/// Runs `action` with `key` added to the path, then takes it off again.
fn inside(path: &mut String, key: &str, action: impl FnOnce(&mut String)) {
    let len = path.len();
    path.push('/');
    path.push_str(&key.replace('~', "~0").replace('/', "~1"));
    action(path);
    path.truncate(len);
}

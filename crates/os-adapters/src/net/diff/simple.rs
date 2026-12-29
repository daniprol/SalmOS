//! Changes for viewers with SalmOS 0.6.0 and older, which can only set and remove a value.

use os_core::PatchOp;
use serde_json::Value;

use super::{diff_object, inside, set};

/// The changes that turn `old` into `new`. Empty when they are equal.
pub fn simple_diff(old: &Value, new: &Value) -> Vec<PatchOp> {
    let mut ops = Vec::new();
    diff_value(&mut String::new(), old, new, &mut ops);
    ops
}

fn diff_value(path: &mut String, old: &Value, new: &Value, ops: &mut Vec<PatchOp>) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            diff_object(path, old, new, ops, &diff_value);
        }
        (Value::Array(old), Value::Array(new)) => diff_array(path, old, new, ops),
        _ if old == new => {}
        _ => ops.push(set(path, new)),
    }
}

/// Compares item by item when the length is the same. Otherwise it recognises the two common
/// cases, new items at the end and items removed from one place, and else sends the whole list.
fn diff_array(path: &mut String, old: &[Value], new: &[Value], ops: &mut Vec<PatchOp>) {
    if old.len() == new.len() {
        if many_small_changes(old, new) {
            ops.push(set(path, &Value::from(new)));
            return;
        }
        for (index, (before, after)) in old.iter().zip(new).enumerate() {
            inside(path, &index.to_string(), |path| diff_value(path, before, after, ops));
        }
        return;
    }

    let same_start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    if same_start == old.len() {
        for (index, value) in new.iter().enumerate().skip(same_start) {
            inside(path, &index.to_string(), |path| ops.push(set(path, value)));
        }
        return;
    }

    let removed = old.len().saturating_sub(new.len());
    let only_removed = removed > 0 && old[same_start + removed..] == new[same_start..];
    if only_removed && removed <= new.len() {
        for index in (same_start..same_start + removed).rev() {
            inside(path, &index.to_string(), |path| {
                ops.push(PatchOp::Remove { path: path.clone() });
            });
        }
    } else {
        ops.push(set(path, &Value::from(new)));
    }
}

/// True when a list of plain values, such as the pixels of a picture, changed so much that one
/// new list is shorter than all the separate changes.
fn many_small_changes(old: &[Value], new: &[Value]) -> bool {
    let plain = new.iter().all(|value| !value.is_object() && !value.is_array());
    plain && old.iter().zip(new).filter(|(a, b)| a != b).count() * 4 > new.len()
}

//! Makes a change of the host in the copy of a viewer. The host finds the changes with `net/diff.rs` in `os-adapters`.
//!
//! Paths are JSON pointers (RFC 6901), such as `/windows/0/title`. In a list, setting the position just after the end
//! adds an item, and removing an item moves the next ones forward.

use serde_json::Value;

use crate::error::OsError;
use crate::ports::PatchOp;

/// Applies changes in order. When it fails, `value` may be half changed: ask for a new copy.
pub fn apply(value: &mut Value, ops: &[PatchOp]) -> Result<(), OsError> {
    for op in ops {
        apply_one(value, op).ok_or_else(|| {
            OsError::Invalid(format!("the change doesn't fit at `{}`", op.path()))
        })?;
    }
    Ok(())
}

impl PatchOp {
    fn path(&self) -> &str {
        match self {
            PatchOp::Set { path, .. }
            | PatchOp::Remove { path }
            | PatchOp::Edit { path, .. }
            | PatchOp::Splice { path, .. } => path,
        }
    }
}

/// `None` when the path leads nowhere, or to something else.
fn apply_one(root: &mut Value, op: &PatchOp) -> Option<()> {
    match op {
        PatchOp::Set { path, value } if path.is_empty() => *root = value.clone(),
        PatchOp::Set { path, value } => match parent_and_key(root, path)? {
            (Value::Object(map), key) => {
                map.insert(key, value.clone());
            }
            (Value::Array(items), key) => {
                let index: usize = key.parse().ok()?;
                if index == items.len() {
                    items.push(value.clone());
                } else {
                    *items.get_mut(index)? = value.clone();
                }
            }
            _ => return None,
        },
        PatchOp::Remove { path } => match parent_and_key(root, path)? {
            (Value::Object(map), key) => {
                map.remove(&key)?;
            }
            (Value::Array(items), key) => {
                let index = key.parse().ok().filter(|index| *index < items.len())?;
                items.remove(index);
            }
            _ => return None,
        },
        PatchOp::Edit { path, at, remove, add } => {
            let Value::String(text) = root.pointer_mut(path)? else { return None };
            let end = at.checked_add(*remove)?;
            // It is `None` in the middle of a letter, too.
            text.get(*at..end)?;
            text.replace_range(*at..end, add);
        }
        PatchOp::Splice { path, at, remove, add } => {
            let Value::Array(items) = root.pointer_mut(path)? else { return None };
            let end = at.checked_add(*remove)?;
            items.get(*at..end)?;
            items.splice(*at..end, add.iter().cloned());
        }
    }
    Some(())
}

fn parent_and_key<'a>(root: &'a mut Value, path: &str) -> Option<(&'a mut Value, String)> {
    let (parent, key) = path.rsplit_once('/')?;
    Some((root.pointer_mut(parent)?, key.replace("~1", "/").replace("~0", "~")))
}

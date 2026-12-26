//! Finds what changed between two JSON values and applies it to a copy somewhere else.
//!
//! Paths are JSON pointers (RFC 6901), such as `/windows/0/title`. In a list, setting the
//! position just after the end adds an item, and removing an item moves the next ones forward.

use os_core::{OsError, PatchOp};
use serde_json::{Map, Value};

/// The changes that turn `old` into `new`. Empty when they are equal.
pub fn diff(old: &Value, new: &Value) -> Vec<PatchOp> {
    let mut ops = Vec::new();
    diff_value(&mut String::new(), old, new, &mut ops);
    ops
}

fn diff_value(path: &mut String, old: &Value, new: &Value, ops: &mut Vec<PatchOp>) {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => diff_object(path, old, new, ops),
        (Value::Array(old), Value::Array(new)) => diff_array(path, old, new, ops),
        _ if old == new => {}
        _ => ops.push(set(path, new)),
    }
}

fn diff_object(
    path: &mut String,
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    ops: &mut Vec<PatchOp>,
) {
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        inside(path, key, |path| ops.push(PatchOp::Remove { path: path.clone() }));
    }
    for (key, value) in new {
        inside(path, key, |path| match old.get(key) {
            Some(before) => diff_value(path, before, value, ops),
            None => ops.push(set(path, value)),
        });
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

/// Applies changes in order. When it fails, `value` may be half changed: ask for a new copy.
pub fn apply(value: &mut Value, ops: &[PatchOp]) -> Result<(), OsError> {
    for op in ops {
        let (PatchOp::Set { path, .. } | PatchOp::Remove { path }) = op;
        apply_one(value, op)
            .ok_or_else(|| OsError::Invalid(format!("the change doesn't fit at `{path}`")))?;
    }
    Ok(())
}

/// `None` when the path leads nowhere.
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
    }
    Some(())
}

fn parent_and_key<'a>(root: &'a mut Value, path: &str) -> Option<(&'a mut Value, String)> {
    let (parent, key) = path.rsplit_once('/')?;
    Some((root.pointer_mut(parent)?, key.replace("~1", "/").replace("~0", "~")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use os_core::{Desktop, TextStyle, UiNode};
    use serde_json::json;

    /// A tiny random number generator (xorshift), so that every run tests the same values.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % limit as u64) as usize
        }

        fn key(&mut self) -> String {
            ["", "a", "a/b", "~", "~1", "/", "0", "1", "-", "ñ"][self.below(10)].into()
        }

        fn value(&mut self, depth: usize) -> Value {
            let len = self.below(5);
            match self.below(if depth == 0 { 4 } else { 8 }) {
                0 => Value::Null,
                1 => json!(self.below(3)),
                2 => json!(self.key()),
                3 => json!(self.below(2) == 0),
                4 | 5 => (0..len).map(|_| self.value(depth - 1)).collect(),
                _ => (0..len).map(|_| (self.key(), self.value(depth - 1))).collect(),
            }
        }

        /// Changes a few things and keeps the rest, like an app does.
        fn edit(&mut self, value: &mut Value) {
            match value {
                Value::Object(map) if !map.is_empty() && self.below(4) > 0 => {
                    let picked = self.below(map.len());
                    if let Some(child) = map.values_mut().nth(picked) {
                        self.edit(child);
                    }
                }
                Value::Array(items) if !items.is_empty() => {
                    let index = self.below(items.len());
                    match self.below(4) {
                        0 => drop(items.remove(index)),
                        1 => items.insert(index, self.value(1)),
                        2 => items.push(self.value(1)),
                        _ => self.edit(&mut items[index]),
                    }
                }
                _ => *value = self.value(2),
            }
        }
    }

    fn assert_diff_works(old: &Value, new: &Value) {
        let ops = diff(old, new);
        let mut patched = old.clone();
        apply(&mut patched, &ops).unwrap_or_else(|error| panic!("{error}: {old} -> {new}"));
        assert_eq!(&patched, new, "from {old} with {ops:?}");
        assert_eq!(ops.is_empty(), old == new);
    }

    #[test]
    fn applying_the_difference_gives_the_new_value() {
        let mut random = Random(0x5A17_0005);
        for _ in 0..3_000 {
            let old = random.value(4);
            assert_diff_works(&old, &random.value(4));

            let mut edited = old.clone();
            for _ in 0..=random.below(3) {
                random.edit(&mut edited);
            }
            assert_diff_works(&old, &edited);
        }
    }

    #[test]
    fn lists_that_grow_or_shrink_send_only_the_difference() {
        let old = json!({ "l": ["a", "b", "c", "d"] });
        assert_eq!(
            diff(&old, &json!({ "l": ["a", "b", "c", "d", "e"] })),
            [PatchOp::Set { path: "/l/4".into(), value: json!("e") }]
        );
        assert_eq!(
            diff(&old, &json!({ "l": ["a", "d"] })),
            [PatchOp::Remove { path: "/l/2".into() }, PatchOp::Remove { path: "/l/1".into() }]
        );
        assert_eq!(
            diff(&old, &json!({ "l": ["new", "a", "b", "c", "d"] })),
            [PatchOp::Set { path: "/l".into(), value: json!(["new", "a", "b", "c", "d"]) }]
        );
    }

    #[test]
    fn a_new_picture_is_one_change() {
        let old = json!({ "pixels": vec![0; 100] });
        assert_eq!(diff(&old, &json!({ "pixels": vec![1; 100] })).len(), 1);
    }

    #[test]
    fn changes_that_do_not_fit_are_errors() {
        let changes = [
            PatchOp::Set { path: "/missing/x".into(), value: json!(1) },
            PatchOp::Set { path: "/list/2".into(), value: json!(1) },
            PatchOp::Set { path: "/list/x".into(), value: json!(1) },
            PatchOp::Set { path: "no slash".into(), value: json!(1) },
            PatchOp::Remove { path: "/list/1".into() },
            PatchOp::Remove { path: "/missing".into() },
            PatchOp::Remove { path: String::new() },
        ];
        for change in changes {
            let mut value = json!({ "list": [0] });
            assert!(apply(&mut value, std::slice::from_ref(&change)).is_err(), "{change:?}");
        }
    }

    #[test]
    fn a_keystroke_is_much_smaller_than_the_desktop() {
        let notes = |text: &str| {
            let input = UiNode::Input {
                id: "edit".into(),
                value: text.into(),
                placeholder: "Write something".into(),
                rows: 12,
                plain: true,
                style: TextStyle::Normal,
                secret: false,
                select_all: false,
                keys: false,
            };
            let items = (0..40).map(|n| format!("Note number {n}")).collect();
            let list = UiNode::List {
                selected: None,
                drops: Vec::new(),
                notes: Vec::new(),
                id: "open".into(),
                items,
                icons: Vec::new(),
                selected_index: Some(0),
            };
            let window = UiNode::Window {
                menus: Vec::new(),
                id: "notes".into(),
                title: "Notes".into(),
                x: 40,
                y: 40,
                w: 400,
                h: 300,
                modal: false,
                flush: false,
                children: vec![list, input],
            };
            serde_json::to_value(Desktop { windows: vec![window], ..Desktop::default() }).unwrap()
        };
        let (before, after) = (notes("Buy mil"), notes("Buy milk"));
        let ops = diff(&before, &after);
        assert_eq!(
            ops,
            [PatchOp::Set { path: "/windows/0/children/1/value".into(), value: json!("Buy milk") }]
        );
        let patch_size = serde_json::to_string(&ops).unwrap().len();
        let snapshot_size = after.to_string().len();
        assert!(patch_size * 10 < snapshot_size, "{patch_size} against {snapshot_size} bytes");
    }
}

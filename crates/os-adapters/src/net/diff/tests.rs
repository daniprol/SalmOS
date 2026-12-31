//! Changes that are found and made again.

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
    for ops in [diff(old, new), simple_diff(old, new)] {
        let mut patched = old.clone();
        apply(&mut patched, &ops).unwrap_or_else(|error| panic!("{error}: {old} -> {new}"));
        assert_eq!(&patched, new, "from {old} with {ops:?}");
        assert_eq!(ops.is_empty(), old == new);
    }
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
fn older_viewers_get_lists_that_grow_or_shrink_send_only_the_difference() {
    let old = json!({ "l": ["a", "b", "c", "d"] });
    assert_eq!(
        simple_diff(&old, &json!({ "l": ["a", "b", "c", "d", "e"] })),
        [PatchOp::Set { path: "/l/4".into(), value: json!("e") }]
    );
    assert_eq!(
        simple_diff(&old, &json!({ "l": ["a", "d"] })),
        [PatchOp::Remove { path: "/l/2".into() }, PatchOp::Remove { path: "/l/1".into() }]
    );
    assert_eq!(
        simple_diff(&old, &json!({ "l": ["new", "a", "b", "c", "d"] })),
        [PatchOp::Set { path: "/l".into(), value: json!(["new", "a", "b", "c", "d"]) }]
    );
}

#[test]
fn a_new_picture_is_one_change() {
    let old = json!({ "pixels": vec![0; 100] });
    assert_eq!(diff(&old, &json!({ "pixels": vec![1; 100] })).len(), 1);
}

fn edit(path: &str, at: usize, remove: usize) -> PatchOp {
    PatchOp::Edit { path: path.into(), at, remove, add: "x".into() }
}

fn splice(path: &str, at: usize, remove: usize) -> PatchOp {
    PatchOp::Splice { path: path.into(), at, remove, add: vec![json!("x")] }
}

#[test]
fn a_letter_in_a_long_text_is_a_letter() {
    let words = "Größe und Maß. ".repeat(20);
    for (add, old, new) in [
        ("x", format!("{words}{words}"), format!("{words}x{words}")),
        // The two begin with the same byte, so only the whole letter fits.
        ("ö", format!("{words}ü{words}"), format!("{words}ö{words}")),
    ] {
        let ops = diff(&json!({ "value": old }), &json!({ "value": new }));
        let [PatchOp::Edit { add: added, remove, .. }] = &ops[..] else { panic!("{ops:?}") };
        assert_eq!((added.as_str(), *remove), (add, old.len() + add.len() - new.len()));
        assert_diff_works(&json!(old), &json!(new));
    }
}

#[test]
fn a_list_that_scrolls_sends_only_the_new_lines() {
    let lines = |from: usize, to: usize| {
        let line = |n| if n % 3 == 0 { json!({ "t": "" }) } else { json!({ "t": n }) };
        json!({ "lines": (from..to).map(line).collect::<Vec<_>>() })
    };
    for (new, count) in [(lines(5, 105), 5), (lines(0, 90), 0), (lines(12, 98), 0)] {
        let old = lines(0, 100);
        for (old, new) in [(&old, &new), (&new, &old)] {
            assert_diff_works(old, new);
            let ops = diff(old, new);
            let added = |op: &PatchOp| match op {
                PatchOp::Splice { add, .. } => add.len(),
                other => panic!("{other:?}"),
            };
            let added: usize = ops.iter().map(added).sum();
            let least = count.max(
                new["lines"]
                    .as_array()
                    .unwrap()
                    .len()
                    .saturating_sub(old["lines"].as_array().unwrap().len()),
            );
            assert!(added <= least + 1, "{added} instead of {least}");
        }
    }
}

#[test]
fn a_window_that_opens_does_not_send_the_others_again() {
    let window = |id: &str, title: &str| {
        json!({ "type": "window", "id": id, "title": title,
        "children": [{ "type": "text", "content": "Words ".repeat(50) }] })
    };
    let old = json!({ "windows": [window("a", "A"), window("b", "B")] });
    let new = json!({ "windows": [window("a", "A 2"), window("c", "C"), window("b", "B 2")] });
    assert_diff_works(&old, &new);
    let ops = diff(&old, &new);
    let PatchOp::Splice { add, remove: 0, at: 1, .. } = &ops[2] else { panic!("{ops:?}") };
    assert_eq!((ops.len(), add.len()), (3, 1));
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
        edit("/list", 0, 0),
        edit("/text", 4, 1),
        // In the middle of a letter.
        edit("/text", 1, 1),
        edit("/text", 1, usize::MAX),
        splice("/text", 0, 0),
        splice("/list", 1, 1),
    ];
    for change in changes {
        let mut value = json!({ "list": [0], "text": "aña" });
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
            own: false,
        };
        let items = (0..40).map(|n| format!("Note number {n}")).collect();
        let list = UiNode::List {
            depths: Vec::new(),
            selected: None,
            drops: Vec::new(),
            gives: Vec::new(),
            notes: Vec::new(),
            id: "open".into(),
            items,
            icons: Vec::new(),
            selected_index: Some(0),
            tones: Vec::new(),
        };
        let window = UiNode::Window {
            menus: Vec::new(),
            takes: Vec::new(),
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

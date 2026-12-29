//! Only what is different gets drawn. The picture must be the same as one that is drawn from scratch.

use os_core::{Outlined, OutlinedPart, Sizes};

use super::*;
use crate::ui::view_state::{BoxState, Switcher};

const ROOM: (i32, i32) = (640, 400);

/// Something of every kind, in two windows that lie over each other.
fn full_desktop() -> Desktop {
    let pixels: Vec<u32> = (0..64).map(|at| at * 0x03_0201).collect();
    let left = json!([
        { "type": "row", "children": [
            { "type": "menu", "id": "file", "label": "File", "items": ["New", "-", "Save"] },
            { "type": "button", "id": "save", "label": "Save" }
        ] },
        { "type": "input", "id": "title", "value": "Groceries 🐟 鮭" },
        { "type": "progress", "value": 3.0, "max": 7.0 },
        { "type": "checkbox", "id": "done", "label": "Done", "checked": true },
        { "type": "radio", "id": "size", "options": ["S", "L"], "selected_index": 1 },
        { "type": "bitmap_box", "w": 8, "h": 8, "pixels": pixels },
        { "type": "list", "id": "tags", "items": ["food", "home", "work", "other", "more", "last"] }
    ]);
    let right = json!([
        { "type": "tabs", "id": "tabs", "labels": ["One", "Two"], "selected_index": 0 },
        { "type": "table", "id": "t", "headers": ["A", "B"], "rows": [["1", "x"], ["2", "y"], ["3", "z"]] },
        { "type": "chart", "kind": "bars", "values": [2.0, 5.0, 3.0], "labels": ["a", "b", "c"] },
        { "type": "slider", "id": "s", "min": 0.0, "max": 9.0, "value": 4.0 },
        { "type": "text", "content": "A longer text that goes over more than one line in this window." }
    ]);
    let mut desktop = desktop_with(vec![
        window("left", [30, 20, 300, 330], left),
        window("right", [250, 60, 320, 300], right),
    ]);
    let icon = json!({ "type": "icon", "id": "trash", "name": "trash", "label": "Bin" });
    desktop.icons = vec![node(icon)];
    desktop
}

type Step = fn(&mut Desktop, &mut ViewState);

/// What happens on it, one after the other.
const STEPS: &[Step] = &[
    |_, view| view.focus = Some(key("left", "title")),
    |_, view| view.caret.position = 3,
    |_, view| view.hovered = Some(key("left", "save")),
    |_, view| view.pressed = Some(key("left", "save")),
    |_, view| view.tip = Some(key("left", "save")),
    |_, view| (view.tip, view.pressed) = (None, None),
    |_, view| view.open = Some(key("left", "file")),
    |_, view| view.popup_item = Some(2),
    |_, view| view.open = None,
    |_, view| view.scroll = [(key("left", "tags"), 17)].into(),
    |_, view| view.dragging = Some(("right".into(), Rect::new(200, 41, 320, 300))),
    |_, view| view.dragging = Some(("right".into(), Rect::new(-90, 141, 320, 300))),
    |_, view| view.dragging = None,
    |desktop, _| {
        desktop.windows.swap(0, 1);
        desktop.focused = Some("left".into());
    },
    |_, view| view.pointed = Some(key("left", "save")),
    |desktop, view| {
        let parts = [(
            "left".into(),
            Outlined { parts: vec![OutlinedPart::default()], ..Outlined::default() },
        )];
        desktop.outlined = parts.into();
        view.outlined = [("left".into(), 0.4)].into();
    },
    |_, view| view.outlined = [("left".into(), 1.0)].into(),
    |_, view| {
        view.agent_box = BoxState { open: true, draft: "Hello".into(), ..BoxState::default() }
    },
    |_, view| view.agent_box = BoxState::default(),
    |_, view| {
        view.switcher = Some(Switcher { windows: vec!["left".into(), "right".into()], chosen: 1 });
    },
    |_, view| view.switcher = None,
    |_, view| view.clock = "18:42".into(),
    |desktop, _| desktop.questions = vec![question("a.txt")],
    |desktop, _| desktop.questions.clear(),
    |desktop, _| desktop.sizes = Sizes { text: 125, ..Sizes::default() },
    |desktop, _| desktop.windows.truncate(1),
    |desktop, _| desktop.theme = "win95".into(),
    |desktop, _| desktop.windows.clear(),
];

fn difference(a: &Sheet, b: &Sheet) -> u8 {
    let pairs = a.pixels().iter().zip(b.pixels());
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or_default()
}

/// Each theme gets one of the scales.
#[test]
fn a_changed_picture_is_the_same_as_a_new_one_in_every_theme() {
    let themes = Themes::built_in();
    for (index, theme) in themes.all().iter().enumerate() {
        let scale = [1.0, 1.25, 1.5][index % 3];
        let (mut desktop, mut view) = (full_desktop(), ViewState::default());
        desktop.theme.clone_from(&theme.id);
        let mut kept = Sheet::new(ROOM.0, ROOM.1, scale);
        paint(&desktop, &themes, &view, &mut kept);
        for (number, step) in STEPS.iter().enumerate() {
            step(&mut desktop, &mut view);
            paint(&desktop, &themes, &view, &mut kept);
            let mut fresh = Sheet::new(ROOM.0, ROOM.1, scale);
            paint(&desktop, &themes, &view, &mut fresh);
            // Blurs are rounded a little differently.
            let difference = difference(&kept, &fresh);
            assert!(difference <= 1, "{} at {scale}, step {number}: {difference}", theme.id);
        }
    }
}

#[test]
fn a_small_change_draws_a_small_part() {
    let themes = Themes::built_in();
    for theme in themes.all() {
        let (mut desktop, mut view) = (full_desktop(), ViewState::default());
        desktop.theme.clone_from(&theme.id);
        view.focus = Some(key("left", "title"));
        let mut sheet = Sheet::new(ROOM.0, ROOM.1, 1.0);
        let mut drawn = |view: &ViewState| -> usize {
            paint(&desktop, &themes, view, &mut sheet);
            sheet.changed_parts().map(|it| (it[2] - it[0]) * (it[3] - it[1])).sum()
        };
        let all = (ROOM.0 * ROOM.1) as usize;
        assert_eq!(drawn(&view), all, "{}", theme.id);
        assert_eq!(drawn(&view), 0, "{}", theme.id);
        view.caret.position = 4;
        let small = drawn(&view);
        assert!(small > 0 && small < all / 10, "{}: {small} of {all}", theme.id);
    }
}

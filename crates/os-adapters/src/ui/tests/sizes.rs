//! Larger letters, icons and buttons, on the smallest screen and at every scale.

use os_core::display::{LEAST_ROOM, PARTS, SCALES};
use os_core::{Sizes, UiNode};

use super::*;
use crate::ui::view_state::{BOX_INPUT, BoxState};

/// Every part alone as small and as large as the settings offer, and all of them together.
fn extremes() -> Vec<Sizes> {
    let one = |key: &str, size: u16| {
        let mut sizes = json!(Sizes::default());
        sizes[key] = size.into();
        serde_json::from_value(sizes).unwrap()
    };
    let ends = |part: &os_core::display::SizePart| {
        [one(part.key, part.steps[0]), one(part.key, *part.steps.last().unwrap())]
    };
    let all = [80, 150].map(Sizes::all);
    PARTS.iter().flat_map(ends).chain(all).collect()
}

#[test]
fn what_a_person_needs_to_go_back_stays_on_the_smallest_screen() {
    let (w, h) = (LEAST_ROOM.0 as i32, LEAST_ROOM.1 as i32);
    let screen = Rect::new(0, 0, w, h);
    let is_inside = |rect: Rect| {
        let shown = rect.intersect(screen);
        (shown.w, shown.h) == (rect.w, rect.h) && rect.w > 0 && rect.h > 0
    };
    let mut items = vec!["An app"; 17];
    items.extend(["-", "Settings", "History", "Keyboard shortcuts", "About SalmOS"]);
    let bar = json!({ "type": "row", "children": [
        { "type": "menu", "id": "salmos", "label": "SalmOS", "items": items }] });
    let themes = Themes::built_in();
    for sizes in extremes() {
        let mut desktop = desktop_with(vec![notes()]);
        desktop.bar = Some(node(bar.clone()));
        desktop.agent.connected = true;
        desktop.sizes = sizes;
        for theme in themes.all() {
            let theme = themes.in_sizes(&theme.id, sizes);
            let what = |rect: Rect| format!("{} {rect:?} {sizes:?}", theme.id);

            let open = ViewState { open: Some(key("", "salmos")), ..ViewState::default() };
            let layout = layout_desktop(&desktop, &theme, &open, w, h);
            let menu = layout.popup.as_ref().unwrap();
            assert!(is_inside(menu.rect), "menu {}", what(menu.rect));
            let last = menu.items.last().unwrap().rect;
            assert!(is_inside(last) && last.h >= 9, "last item {}", what(last));

            let agent_box = BoxState { open: true, ..BoxState::default() };
            let asking = ViewState { agent_box, ..ViewState::default() };
            let layout = layout_desktop(&desktop, &theme, &asking, w, h);
            let input = layout.agent_box.iter().find(|it| it.id() == Some(BOX_INPUT)).unwrap();
            assert!(is_inside(input.rect), "input {}", what(input.rect));

            desktop.questions = vec![question(&"rm -rf everything; ".repeat(90))];
            let layout = layout_desktop(&desktop, &theme, &ViewState::default(), w, h);
            for answer in ["allow", "deny"] {
                let button = layout.find("q", answer).unwrap();
                assert!(is_inside(button.rect), "{answer} {}", what(button.rect));
                assert!(matches!(hit_center(&layout, button), Some(Hit::Answer(_))), "{answer}");
            }
            desktop.questions.clear();
        }
    }
}

/// At a scale such as 125 % the sides of things don't fall on pixels by themselves.
#[test]
fn a_line_has_the_same_width_everywhere_at_every_scale() {
    let table =
        json!([{ "type": "table", "id": "t", "headers": ["A"], "rows": [["1"], ["2"], ["3"]] }]);
    let mut desktop = desktop_with(vec![window("w", [40, 40, 300, 260], table)]);
    desktop.theme = "shadcn".into();
    let line = theme("shadcn").line;
    for scale in SCALES.map(|scale| f32::from(scale) / 100.0) {
        let mut sheet = Sheet::new(400, 340, scale);
        paint(&desktop, &Themes::built_in(), &ViewState::default(), &mut sheet);
        let column = (200.0 * scale) as usize;
        let is_line = |y: usize| {
            let at = (y * sheet.row() + column) * 4;
            sheet.pixels()[at..at + 3] == [line.0, line.1, line.2]
        };
        let rows: Vec<bool> = (0..(300.0 * scale) as usize).map(is_line).collect();
        let runs = rows.chunk_by(|a, b| a == b).filter(|run| run[0]).map(<[bool]>::len);
        let widths: Vec<usize> = runs.collect();
        let expected = scale.round() as usize;
        assert!(widths.len() >= 4, "{scale} {widths:?}");
        assert!(widths.iter().all(|width| *width == expected), "{scale} {widths:?}");
    }
}

#[test]
fn a_picture_of_a_theme_keeps_the_usual_sizes() {
    let preview = json!([{ "type": "preview", "id": "p", "theme": "win95", "label": "A" }]);
    let mut desktop = desktop_with(vec![window("w", [20, 20, 300, 260], preview)]);
    let height = |desktop: &Desktop| {
        let theme = Themes::built_in().of(desktop);
        let layout = layout_desktop(desktop, &theme, &ViewState::default(), W, H);
        let preview = layout.find("w", "p").unwrap();
        assert!(matches!(*preview.node, UiNode::Preview { .. }));
        preview.rect.h - theme.line_h.round() as i32
    };
    let usual = height(&desktop);
    desktop.sizes = Sizes { text: 150, ..Sizes::default() };
    assert!((height(&desktop) - usual).abs() <= 4);
}

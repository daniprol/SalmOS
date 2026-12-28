//! Where the outlines are.

use os_core::Desktop;
use serde_json::{Value, json};

use super::*;
use crate::ui::layout::layout_desktop;
use crate::ui::{Themes, ViewState};

fn button(id: &str) -> Value {
    json!({ "type": "button", "id": id, "label": id })
}

/// A window of 400 by 300 with these widgets, and the outlines of the parts.
fn outlines(theme: &Theme, children: Value, parts: &[(&[usize], Option<usize>)]) -> Found {
    let window = json!({ "type": "window", "id": "trip", "title": "Trip", "x": 40, "y": 40,
        "w": 400, "h": 300, "children": children });
    let window = serde_json::from_value(window).unwrap();
    let desktop = Desktop { windows: vec![window], ..Desktop::default() };
    let layout = layout_desktop(&desktop, theme, &ViewState::default(), 960, 600);
    let (frame, boxes) = layout.windows[0].split_first().unwrap();
    let Parts::Window(part) = &frame.parts else { panic!("not a window") };
    let part_at =
        |(path, column): &(&[usize], _)| OutlinedPart { path: path.to_vec(), column: *column };
    let outlined =
        Outlined { turn: 1, words: Vec::new(), parts: parts.iter().map(part_at).collect() };
    let rect_of = |id: &str| layout.find("trip", id).unwrap().rect;
    Found {
        outlines: all_outlines(&outlined, frame, part, boxes, theme),
        content: part.content,
        widgets: ["a", "b", "days"].map(|id| layout.find("trip", id).map(|_| rect_of(id))),
    }
}

struct Found {
    outlines: Vec<Rect>,
    content: Rect,
    /// `a`, `b` and `days`.
    widgets: [Option<Rect>; 3],
}

fn has(outer: Rect, inner: Rect) -> bool {
    outer.intersect(inner) == inner
}

#[test]
fn an_outline_is_around_its_widget_and_in_the_window_in_every_theme() {
    for theme in &Themes::built_in().all() {
        let row = json!({ "type": "row", "children": [button("a"), button("b")] });
        let text = json!({ "type": "text", "content": "Plan" });
        let found = outlines(theme, json!([text, row]), &[(&[1, 1], None)]);
        let [a, b, _] = found.widgets.map(Option::unwrap_or_default);
        let [outline] = found.outlines[..] else { panic!("{}", theme.id) };
        assert!(has(outline, b) && !has(outline, a), "{}: {outline:?} {b:?}", theme.id);
        assert!(has(found.content, outline), "{}: {outline:?}", theme.id);
    }
}

#[test]
fn neighbors_have_one_outline_together() {
    let theme = &*Themes::built_in().find("upstream");
    let row = json!({ "type": "row", "gap": 4, "children": [button("a"), button("b")] });
    let found = outlines(theme, json!([row]), &[(&[0, 0], None), (&[0, 1], None)]);
    let [a, b, _] = found.widgets.map(Option::unwrap_or_default);
    let [outline] = found.outlines[..] else { panic!("{:?}", found.outlines) };
    assert!(has(outline, a.union(b)));
}

#[test]
fn a_new_column_has_an_outline_and_not_its_table() {
    let theme = &*Themes::built_in().find("upstream");
    let days = json!({ "type": "table", "id": "days", "headers": ["Day", "Cost", "Place"],
        "rows": [["1", "20", "Lugo"], ["2", "35", "Vigo"]] });
    let found = outlines(theme, json!([days]), &[(&[0], Some(1))]);
    let table = found.widgets[2].unwrap();
    let [outline] = found.outlines[..] else { panic!("{:?}", found.outlines) };
    assert!(outline.x > table.x + 20 && outline.right() < table.right() - 20, "{outline:?}");
}

#[test]
fn what_is_scrolled_out_of_view_has_a_line_at_the_edge() {
    let theme = &*Themes::built_in().find("upstream");
    let mut children = vec![button("a"); 30];
    children.push(button("b"));
    let found = outlines(theme, children.into(), &[(&[30], None)]);
    let [outline] = found.outlines[..] else { panic!("{:?}", found.outlines) };
    assert!(
        (outline.w, outline.h) == EDGE && outline.bottom() + 1 == found.content.bottom(),
        "{outline:?}"
    );
}

#[test]
fn a_new_look_is_around_everything_and_what_is_gone_has_no_outline() {
    let theme = &*Themes::built_in().find("upstream");
    let found = outlines(theme, json!([button("a")]), &[(&[], None)]);
    assert!(found.outlines[0].w > found.content.w - 20 && has(found.content, found.outlines[0]));
    assert_eq!(outlines(theme, json!([button("a")]), &[(&[4, 1], None)]).outlines, []);
}

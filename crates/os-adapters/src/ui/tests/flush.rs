//! Tests of windows from edge to edge, and of the widgets that everyday apps are made of.

use os_core::theme::Color;

use super::*;
use crate::ui::layout::{RowsPart, Surface, TextArea};
use crate::ui::view_state::Caret;

fn page(rect: [i32; 4], children: Value) -> UiNode {
    let mut page = window("w", rect, children);
    let UiNode::Window { flush, .. } = &mut page else { panic!("not a window") };
    *flush = true;
    page
}

fn notes_page(rect: [i32; 4]) -> Desktop {
    let list = json!({ "type": "list", "id": "pick", "items": ["Groceries", "Ideas"] });
    let tools = json!({ "type": "row", "children": [
        { "type": "button", "id": "new", "label": "", "icon": "plus" }
    ] });
    let writing = json!({ "type": "column", "children": [
        { "type": "input", "id": "title", "value": "Ideas", "plain": true, "style": "heading" },
        { "type": "input", "id": "body", "value": "one\ntwo", "plain": true, "rows": 8 },
        { "type": "text", "content": "Saved", "style": "dim", "align": "right" }
    ] });
    let split = json!([{ "type": "split_pane", "ratio": 0.34, "right": writing,
        "left": { "type": "column", "children": [tools, list] } }]);
    desktop_with(vec![page(rect, split)])
}

fn text_of<'l>(layout: &'l ScreenLayout, id: &str) -> &'l TextArea {
    match &layout.find("w", id).unwrap().parts {
        Parts::TextArea(area) => area,
        other => panic!("not a text: {other:?}"),
    }
}

fn rows_of<'l>(layout: &'l ScreenLayout, id: &str) -> &'l RowsPart {
    match &layout.find("w", id).unwrap().parts {
        Parts::Rows(rows) => rows,
        other => panic!("no rows: {other:?}"),
    }
}

#[test]
fn a_page_uses_the_whole_window() {
    let desktop = notes_page([0, 0, 386, 206]);
    // Win95 has a frame of 3 and a title bar of 14.
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let rect = |id: &str| layout.find("w", id).unwrap().rect;
    assert_eq!(rect("new"), Rect::new(3 + 6, 17 + 3, 20, 16));
    assert_eq!((rect("pick").x, rect("pick").y, rect("pick").bottom()), (3, 17 + 22, 203));
    assert!(rect("pick").w <= 130, "the list is a sidebar");
    let left = rect("pick").right() + 1;
    assert_eq!(rect("title"), Rect::new(left, 17, 383 - left, 26));
    assert_eq!((rect("body").x, rect("body").y), (left, 17 + 26));
    assert_eq!(rect("body").right(), 383, "a click beside the text is a click into it");
    assert_eq!(text_of(&layout, "title").x, text_of(&layout, "body").x, "one left edge");
    assert_eq!(rows_of(&layout, "pick").rows[0].1.w, rect("pick").w);
    assert_eq!(layout.find("w", "pick").unwrap().surface, Surface::Page, "no box");
}

#[test]
fn the_text_of_a_page_shrinks_first_and_then_the_window_scrolls() {
    for name in ["win95", "aurora"] {
        for h in [60, 90, 130] {
            let desktop = notes_page([0, 0, 386, h]);
            let layout = layout_desktop(&desktop, &theme(name), &ViewState::default(), W, H);
            let rect = |id: &str| layout.find("w", id).unwrap().rect;
            assert!(rect("title").bottom() <= rect("body").y, "{name} {h}");
            assert!(rect("body").h >= 36, "{name} {h}");
        }
    }
}

#[test]
fn a_click_in_a_large_title_finds_the_letter() {
    for name in ["win95", "aurora"] {
        let desktop = notes_page([0, 0, 386, 206]);
        for position in 0..=5 {
            let caret = Caret { position, anchor: position, scrolled_away: false };
            let view = ViewState { focus: Some(key("w", "title")), caret, ..Default::default() };
            let layout = layout_desktop(&desktop, &theme(name), &view, W, H);
            let caret = text_of(&layout, "title").caret.unwrap();
            let hit = hit(&layout, caret.x, caret.y + 8);
            assert_eq!(hit, Some(Hit::Input { key: key("w", "title"), position }), "{name}");
        }
    }
}

fn files(width: i32, extra: Value) -> Desktop {
    let mut table = json!({ "type": "table", "id": "t", "headers": ["Name", "Size"],
        "rows": [["notes", "Folder"], ["a.txt", "2 KB"]] });
    table.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    let text = json!({ "type": "scroll", "id": "preview", "children": [] });
    let split = json!({ "type": "split_pane", "ratio": 0.55, "left": table, "right": text });
    desktop_with(vec![page([0, 0, width, 150], json!([split]))])
}

#[test]
fn a_table_with_pictures_gives_the_names_the_space_and_ends_at_the_right() {
    let desktop = files(300, json!({ "icons": ["folder", "file"] }));
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), 500, H);
    let part = rows_of(&layout, "t");
    assert_eq!(part.header.h, 0, "the pictures say what the names are");
    assert!(part.last_is_right);
    let [(name_x, name_w), (size_x, size_w)] = part.columns[..] else { panic!("two columns") };
    assert_eq!((name_x, size_x + size_w), (3 + 16, 297), "to the edge of the window");
    assert!(name_w > size_w * 3);
}

#[test]
fn numbers_end_at_the_right_and_words_do_not() {
    let is_right = |rows: Value| {
        let desktop = files(300, json!({ "rows": rows }));
        let layout = layout_desktop(&desktop, &theme("aurora"), &ViewState::default(), 500, H);
        rows_of(&layout, "t").last_is_right
    };
    assert!(is_right(json!([["Ada", "1815"], ["Alan", ""], ["Grace", "-3.5"]])));
    assert!(!is_right(json!([["Ada", "1815"], ["Alan", "?"]])));
    assert!(!is_right(json!([["Ada", ""]])));
    assert!(!is_right(json!([["1"], ["2"]])), "the only column is no detail");
}

#[test]
fn a_window_that_is_narrow_leaves_out_what_is_beside_a_table() {
    for (width, has_preview) in [(440, true), (400, false)] {
        let desktop = files(width, json!({}));
        let layout = layout_desktop(&desktop, &theme("aurora"), &ViewState::default(), 500, H);
        assert_eq!(layout.find("w", "preview").is_some(), has_preview);
        let table = layout.find("w", "t").unwrap().rect;
        assert_eq!(table.w > width - 10, !has_preview);
    }
}

#[test]
fn a_keypad_fills_its_window_and_pictures_keep_their_size() {
    let button = |n| json!({ "type": "button", "id": format!("k:{n}"), "label": "7" });
    let keys: Vec<_> = (0..20).map(button).collect();
    let grid = json!([{ "type": "text", "content": "0", "style": "heading", "align": "right" },
        { "type": "grid", "cols": 4, "gap": 4, "children": keys }]);
    for name in ["win95", "aurora"] {
        let theme = theme(name);
        let desktop = desktop_with(vec![window("w", [0, 0, 190, 250], grid.clone())]);
        let layout = layout_desktop(&desktop, &theme, &ViewState::default(), W, H);
        let rect = |n: usize| layout.find("w", &format!("k:{n}")).unwrap().rect;
        let edge = i32::from(theme.border + theme.pad);
        assert_eq!((rect(19).right(), rect(19).bottom()), (190 - edge, 250 - edge), "{name}");
        assert!((rect(0).w - rect(3).w).abs() <= 1 && (rect(0).h - rect(16).h).abs() <= 1);
        assert_eq!(rect(1).x - rect(0).right(), 4);
    }
    let picture = json!({ "type": "preview", "id": "p", "theme": "win95" });
    let grid = json!([{ "type": "grid", "cols": 2, "children": [picture] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 300, 250], grid)]);
    let layout = layout_desktop(&desktop, &theme("aurora"), &ViewState::default(), W, H);
    assert!(layout.find("w", "p").unwrap().rect.h < 90);
}

/// How many pixels of a color there are in a part of the picture.
fn count(desktop: &Desktop, theme: &Theme, view: &ViewState, part: Rect, color: Color) -> usize {
    let mut canvas = Canvas::new(W, H);
    paint(desktop, theme, view, &mut canvas);
    let rows = part.y..part.bottom();
    let at = |x: i32, y: i32| canvas.pixels[(y * W + x) as usize];
    rows.map(|y| (part.x..part.right()).filter(|x| at(*x, y) == color.0).count()).sum()
}

#[test]
fn a_finished_task_is_struck_through() {
    let theme = theme("win95");
    let dim_pixels = |checked: bool| {
        let task = json!([{ "type": "checkbox", "id": "t", "label": "iiii iiii",
            "checked": checked, "done_style": true }]);
        let desktop = desktop_with(vec![window("w", [0, 0, 200, 60], task)]);
        let view = ViewState::default();
        let rect = layout_desktop(&desktop, &theme, &view, W, H).find("w", "t").unwrap().rect;
        let line = Rect::new(rect.x + 17, rect.y + 6, 20, 1);
        count(&desktop, &theme, &view, line, theme.colors.dim)
    };
    assert_eq!((dim_pixels(false), dim_pixels(true)), (0, 20));
}

#[test]
fn a_quiet_button_is_drawn_when_the_mouse_is_near() {
    let theme = theme("win95");
    let row = json!([{ "type": "row", "children": [
        { "type": "button", "id": "x", "label": "", "icon": "close", "kind": "quiet" }
    ] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 60], row)]);
    let far = ViewState::default();
    let near = ViewState { near: vec![key("w", "x")], ..ViewState::default() };
    let rect = layout_desktop(&desktop, &theme, &far, W, H).find("w", "x").unwrap().rect;
    assert_eq!(count(&desktop, &theme, &far, rect, theme.colors.text), 0);
    assert!(count(&desktop, &theme, &near, rect, theme.colors.text) > 5);
}

#[test]
fn a_text_at_the_right_ends_at_the_right() {
    let theme = theme("win95");
    let text = json!([{ "type": "text", "content": "7", "style": "heading", "align": "right" }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 60], text)]);
    let ink = |x| {
        let part = Rect::new(x, 20, 20, 30);
        count(&desktop, &theme, &ViewState::default(), part, theme.colors.text)
    };
    assert_eq!(ink(10), 0);
    assert!(ink(200 - 9 - 20) > 10);
}

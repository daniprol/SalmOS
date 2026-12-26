//! Tests of windows from edge to edge, and of the widgets that everyday apps are made of.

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
    let split = json!({ "type": "split_pane", "ratio": 0.34, "left": list, "right": writing });
    desktop_with(vec![page(rect, json!([tools, split]))])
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
    // Windows 95 has a frame of 4 and a title bar of 18, and its toolbar is 30 high.
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let rect = |id: &str| layout.find("w", id).unwrap().rect;
    assert_eq!(rect("new"), Rect::new(4 + 2, 22 + 2, 24, 24));
    assert_eq!((rect("pick").x, rect("pick").y, rect("pick").bottom()), (4, 22 + 30, 202));
    assert!(rect("pick").w <= 130, "the list is a sidebar");
    let left = rect("pick").right();
    assert_eq!(rect("title"), Rect::new(left, 22 + 30, 382 - left, 39));
    assert_eq!((rect("body").x, rect("body").y), (left, 22 + 30 + 39));
    assert_eq!(rect("body").right(), 382, "a click beside the text is a click into it");
    assert_eq!(text_of(&layout, "title").x, text_of(&layout, "body").x, "one left edge");
    assert_eq!(rows_of(&layout, "pick").rows[0].1.w, rect("pick").w - 4 * 2);
    assert_eq!(layout.find("w", "pick").unwrap().surface, Surface::Side, "no box");
}

#[test]
fn the_text_of_a_page_shrinks_first_and_then_the_window_scrolls() {
    for name in ["win95", "shadcn"] {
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
    for name in ["win95", "shadcn"] {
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
        "rows": [["notes", ""], ["a.txt", "2 KB"]] });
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
    assert!(part.last_is_right);
    let [(name_x, name_w), (size_x, size_w)] = part.columns[..] else { panic!("two columns") };
    assert_eq!((name_x, size_x + size_w), (8 + 24, 292), "to the edge of the list");
    assert!(name_w > size_w * 3);
}

#[test]
fn numbers_end_at_the_right_and_words_do_not() {
    let is_right = |rows: Value| {
        let desktop = files(300, json!({ "rows": rows }));
        let layout = layout_desktop(&desktop, &theme("shadcn"), &ViewState::default(), 500, H);
        rows_of(&layout, "t").last_is_right
    };
    assert!(is_right(json!([["Ada", "1815"], ["Alan", ""], ["Grace", "-3.5"]])));
    assert!(!is_right(json!([["Ada", "1815"], ["Alan", "?"]])));
    assert!(!is_right(json!([["Ada", ""]])));
    assert!(!is_right(json!([["1"], ["2"]])), "the only column is no detail");
}

#[test]
fn a_window_that_is_narrow_leaves_out_what_is_beside_a_table() {
    for (width, has_preview) in [(600, true), (540, false)] {
        let desktop = files(width, json!({}));
        let layout = layout_desktop(&desktop, &theme("shadcn"), &ViewState::default(), 640, H);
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
    for name in ["win95", "shadcn"] {
        let theme = theme(name);
        let desktop = desktop_with(vec![window("w", [0, 0, 220, 320], grid.clone())]);
        let layout = layout_desktop(&desktop, &theme, &ViewState::default(), W, H);
        let rect = |n: usize| layout.find("w", &format!("k:{n}")).unwrap().rect;
        let Parts::Window(part) = &layout.windows[0][0].parts else { panic!("not a window") };
        let end = part.content.inset(theme.pad as i32);
        assert_eq!((rect(19).right(), rect(19).bottom()), (end.right(), end.bottom()), "{name}");
        assert!((rect(0).w - rect(3).w).abs() <= 1 && (rect(0).h - rect(16).h).abs() <= 1);
        assert_eq!(rect(1).x - rect(0).right(), 4);
    }
    let picture = json!({ "type": "preview", "id": "p", "theme": "win95" });
    let grid = json!([{ "type": "grid", "cols": 2, "children": [picture] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 300, 250], grid)]);
    let layout = layout_desktop(&desktop, &theme("shadcn"), &ViewState::default(), W, H);
    assert!(layout.find("w", "p").unwrap().rect.h < 90);
}

/// How many pixels in a part of a Windows 95 screen have a color.
fn count(desktop: &Desktop, view: &ViewState, part: Rect, color: u32) -> usize {
    Picture::new(desktop, "win95", view, (W, H), 1).count(part, color)
}

const BLACK: u32 = 0;

#[test]
fn a_finished_task_is_struck_through() {
    let longest_line = |checked: bool| {
        let task = json!([{ "type": "checkbox", "id": "t", "label": "iiii iiii",
            "checked": checked, "done_style": true }]);
        let desktop = desktop_with(vec![window("w", [0, 0, 200, 80], task)]);
        let view = ViewState::default();
        let theme = theme("win95");
        let rect = layout_desktop(&desktop, &theme, &view, W, H).find("w", "t").unwrap().rect;
        let dim = u32::from_be_bytes([0, theme.dim.0, theme.dim.1, theme.dim.2]);
        let line = |y| count(&desktop, &view, Rect::new(rect.x + 21, y, 16, 1), dim);
        (rect.y..rect.bottom()).map(line).max()
    };
    assert_eq!((longest_line(false), longest_line(true)), (Some(0), Some(16)));
}

#[test]
fn a_quiet_button_is_drawn_when_the_mouse_is_near() {
    let row = json!([{ "type": "row", "children": [
        { "type": "button", "id": "x", "label": "", "icon": "close", "kind": "quiet" }
    ] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 80], row)]);
    let far = ViewState::default();
    let near = ViewState { near: vec![key("w", "x")], ..ViewState::default() };
    let layout = layout_desktop(&desktop, &theme("win95"), &far, W, H);
    let rect = layout.find("w", "x").unwrap().rect;
    assert_eq!(count(&desktop, &far, rect, BLACK), 0);
    assert!(count(&desktop, &near, rect, BLACK) > 5);
}

#[test]
fn a_text_at_the_right_ends_at_the_right() {
    let text = json!([{ "type": "text", "content": "7", "style": "heading", "align": "right" }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 80], text)]);
    let ink = |x| count(&desktop, &ViewState::default(), Rect::new(x, 26, 20, 40), BLACK);
    assert_eq!(ink(20), 0);
    assert!(ink(200 - 18 - 20) > 10);
}

#[test]
fn a_long_text_in_a_toolbar_stays_in_one_line() {
    let long = "all about salmon and other fish ".repeat(10);
    let tools = json!({ "type": "row", "children": [
        { "type": "text", "content": "#salmos", "style": "strong" },
        { "type": "text", "content": long, "style": "dim" },
        { "type": "button", "id": "menu", "label": "", "icon": "menu" }
    ] });
    let list = json!({ "type": "list", "id": "pick", "items": ["a"] });
    let desktop = desktop_with(vec![page([0, 0, 386, 206], json!([tools, list]))]);
    for name in ["win95", "shadcn"] {
        let layout = layout_desktop(&desktop, &theme(name), &ViewState::default(), W, H);
        let rect = |id: &str| layout.find("w", id).unwrap().rect;
        assert!(rect("menu").right() <= 386, "{name}");
        assert!(rect("pick").y - rect("menu").bottom() < 16, "{name}: one line high");
    }
}

#[test]
fn an_error_among_other_things_has_room_for_its_box() {
    let below = json!({ "type": "column", "children": [
        { "type": "text", "content": "Type a name first", "style": "error" },
        { "type": "button", "id": "ok", "label": "OK" }
    ] });
    let list = json!({ "type": "list", "id": "pick", "items": ["a"] });
    let desktop = desktop_with(vec![page([0, 0, 386, 206], json!([list, below]))]);
    for name in ["win95", "shadcn"] {
        let theme = theme(name);
        let layout = layout_desktop(&desktop, &theme, &ViewState::default(), W, H);
        let is_error = |it: &Placed| matches!(&*it.node, UiNode::Text { .. });
        let error = layout.all().find(|it| is_error(it)).unwrap().rect;
        assert!(error.h as f32 >= theme.body.size + 14.0, "{name}: {error:?}");
        assert!(error.bottom() <= layout.find("w", "ok").unwrap().rect.y, "{name}");
    }
}

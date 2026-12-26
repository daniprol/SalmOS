//! Tests of how widgets share a space that is too small or too large for them.

use super::*;
use crate::ui::agent_box::ASK;
use crate::ui::ascii::ascii;

#[test]
fn widgets_never_overlap_when_a_window_is_too_low_for_them() {
    let rows: Vec<_> = (0..9).map(|n| json!([format!("row {n}")])).collect();
    let children = json!([
        { "type": "tabs", "id": "t", "labels": ["One"], "active": 0, "children": [
            { "type": "table", "id": "rows", "headers": ["A"], "rows": rows },
            { "type": "button", "id": "in_tab", "label": "B" }
        ] },
        { "type": "button", "id": "below", "label": "B" }
    ]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 90], children)]);
    for name in ["win95", "shadcn"] {
        let layout = layout_desktop(&desktop, &theme(name), &ViewState::default(), W, H);
        let rect = |widget: &str| layout.find("w", widget).unwrap().rect;
        assert!(rect("rows").h >= 36, "{name}");
        assert!(rect("rows").bottom() <= rect("in_tab").y, "{name}");
        assert!(rect("in_tab").bottom() <= rect("below").y, "{name}");
    }
}

#[test]
fn a_crowded_row_cuts_its_longest_label() {
    let children = json!([{ "type": "row", "children": [
        { "type": "button", "id": "long", "label": "Copy everything to the clipboard" },
        { "type": "button", "id": "ok", "label": "OK" }
    ] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 200, 90], children)]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let rect = |widget: &str| layout.find("w", widget).unwrap().rect;
    assert_eq!(rect("ok").w, 75);
    assert_eq!(rect("ok").right(), 200 - 4 - 12);
    assert!(rect("long").right() < rect("ok").x);
}

#[test]
fn the_widest_column_of_a_table_gets_the_spare_width() {
    let table = json!([{ "type": "table", "id": "t", "headers": ["When", "What"],
        "rows": [["10:42", "a long sentence"]] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 300, 90], table)]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let Parts::Rows(part) = &layout.find("w", "t").unwrap().parts else { panic!("not a table") };
    let [(_, when), (_, what)] = part.columns[..] else { panic!("not two columns") };
    assert!(when < 70 && what > 180, "{when} {what}");
}

#[test]
fn columns_in_a_row_start_at_the_top() {
    let column = |ids: &[&str]| {
        let buttons = ids.iter().map(|id| json!({ "type": "button", "id": id, "label": id }));
        json!({ "type": "column", "children": buttons.collect::<Vec<_>>() })
    };
    let row = json!([{ "type": "row", "children": [column(&["a", "b", "c"]), column(&["d"])] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 300, 200], row)]);
    let layout = layout_desktop(&desktop, &theme("win95"), &ViewState::default(), W, H);
    let y = |widget: &str| layout.find("w", widget).unwrap().rect.y;
    assert_eq!(y("a"), y("d"));
}

#[test]
fn the_clock_is_in_the_middle_of_the_height_of_the_bar() {
    let desktop = desktop_with(vec![]);
    let view = ViewState { clock: "20:27".into(), ..ViewState::default() };
    for theme in &Themes::built_in().all() {
        let layout = layout_desktop(&desktop, theme, &view, 1280, 720);
        let clock = layout.bar.iter().find(|it| matches!(it.parts, Parts::Clock)).unwrap();
        let ask = layout.bar.iter().find(|it| it.node.id() == Some(ASK)).unwrap();
        let middle = |rect: Rect| rect.y + rect.h / 2;
        assert!((middle(clock.rect) - middle(ask.rect)).abs() <= 1, "{}", theme.id);
        assert!(ascii(&layout).contains("20:27"), "{}", theme.id);
    }
}

#[test]
fn a_table_on_a_scrolling_page_shows_all_of_its_rows() {
    let rows: Vec<_> = (0..4).map(|n| json!([format!("row {n}")])).collect();
    let table = json!({ "type": "table", "id": "t", "headers": ["A"], "rows": rows });
    let page = json!([{ "type": "scroll", "id": "page", "children": [table] }]);
    let desktop = desktop_with(vec![window("w", [0, 0, 300, 300], page)]);
    for theme in &Themes::built_in().all() {
        let layout = layout_desktop(&desktop, theme, &ViewState::default(), W, H);
        let Parts::Rows(part) = &layout.find("w", "t").unwrap().parts else {
            panic!("not a table")
        };
        assert!(part.scroll.is_none(), "{}", theme.id);
    }
}

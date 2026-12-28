//! Tests of what the fit check says about a window, and of what it doesn't complain about.

use super::*;

fn check(window: Value) -> Vec<String> {
    fit_check()(&node(window))
}

/// A window of 480 by 340 pixels.
fn of(children: Value) -> Vec<String> {
    check(json!({ "type": "window", "title": "", "children": children }))
}

fn flush(children: Value) -> Vec<String> {
    check(json!({ "type": "window", "title": "", "flush": true, "children": children }))
}

fn button(label: &str) -> Value {
    json!({ "type": "button", "id": label, "label": label })
}

fn text(content: &str) -> Value {
    json!({ "type": "text", "content": content })
}

fn buttons(count: usize) -> Vec<Value> {
    (1..=count).map(|index| button(&format!("Button {index}"))).collect()
}

fn row(children: Vec<Value>) -> Value {
    json!({ "type": "row", "children": children })
}

fn list(count: usize) -> Value {
    json!({ "type": "list", "id": "l", "items": vec!["a"; count] })
}

/// There is one sentence, and it has these parts.
fn assert_says(found: &[String], parts: &[&str]) {
    assert_eq!(found.len(), 1, "{found:#?}");
    for part in parts {
        assert!(found[0].contains(part), "{part} is not in: {}", found[0]);
    }
}

#[test]
fn a_row_that_is_too_wide_names_the_buttons_that_nobody_can_press() {
    let found = of(json!([row(buttons(8))]));
    assert_says(
        &found,
        &[
            "the button \"Button 8\" is cut off at the right",
            "Row needs at least",
            "and has 446. Use",
        ],
    );
    // Only the buttons at the end are gone. The labels of others are cut.
    assert_says(&found, &["\"Button 1\", ", "more show only a part of their text"]);
    assert!(of(json!([row(buttons(4))])).is_empty());
}

#[test]
fn a_row_can_cover_what_is_beside_its_column() {
    let left = json!({ "type": "column", "children": [row(buttons(4)), list(2)] });
    let split = json!({ "type": "split_pane", "ratio": 0.5, "left": left, "right": text("a") });
    assert_says(&of(json!([split])), &["the button \"Button 4\" overlaps what is beside it"]);
}

#[test]
fn labels_that_are_cut_are_named_with_the_reason() {
    let long = "A label with so many words that no window of the usual size can show all of it";
    let checkbox = json!({ "type": "checkbox", "id": "c", "label": long });
    assert_says(
        &of(json!([checkbox])),
        &["the checkbox \"A label", "the window is 480 pixels wide"],
    );
    let radio = json!({ "type": "radio", "id": "r", "options": ["Short", long] });
    assert_says(&of(json!([radio])), &["the option \"A label", "shows only a part of its text"]);
    let grid = json!({ "type": "grid", "cols": 5, "children": [button("Multiply by two")] });
    assert_says(&of(json!([grid])), &["\"Multiply by two\" shows only", "each of the 5 columns"]);
    let select = json!({ "type": "select", "id": "s", "options": [long] });
    assert_says(&of(json!([select])), &["the select \"s\" shows only a part of its text"]);
}

#[test]
fn widgets_without_enough_width_to_be_useful_are_named() {
    let input = json!({ "type": "input", "id": "amount", "placeholder": "Amount" });
    let crowded = row(vec![
        text("Description"),
        input,
        button(&"Long label ".repeat(3)),
        button(&"And another ".repeat(3)),
    ]);
    let found = of(json!([crowded]));
    assert_says(&found, &["the text \"Description\" is so narrow that a word or number breaks"]);
    assert_says(&found, &["the input \"amount\" has almost no width"]);

    let split = json!({ "type": "split_pane", "ratio": 0.05, "left": list(1), "right": text("a") });
    assert_says(
        &of(json!([split])),
        &["the left side of a SplitPane has almost no width", "ratio"],
    );
}

#[test]
fn a_number_stays_on_one_line() {
    let cards = |value: &str| {
        let card = json!({ "type": "group", "label": "", "children": [
            { "type": "text", "content": value, "style": "heading" }] });
        of(json!([{ "type": "grid", "cols": 5, "children": vec![card; 5] }]))
    };
    // Each theme with another width of a cell has a sentence.
    let found = cards("12 480 €");
    assert!(!found.is_empty());
    for sentence in found {
        assert!(sentence.contains("the text \"12 480 €\""), "{sentence}");
        assert!(sentence.contains("so narrow that"), "{sentence}");
    }
    assert_eq!(cards("7"), Vec::<String>::new());
}

#[test]
fn what_is_below_the_edge_is_named_only_where_nothing_scrolls() {
    let mut page = vec![list(30)];
    page.extend(buttons(7));
    let tabs = json!({ "type": "tabs", "id": "t", "labels": ["A"], "children": page });
    let found = flush(json!([row(vec![button("New")]), tabs, text("Ready")]));
    assert_says(&found, &["\"Button 4\"", "too far down to be seen", "does not scroll"]);
    // This window scrolls as a whole.
    assert!(of(json!([tabs])).is_empty());
    assert!(of(json!(buttons(30))).is_empty());
    assert!(flush(json!(buttons(30))).is_empty());
}

#[test]
fn the_strips_of_a_window_are_one_line() {
    let long = "A text that is much too long for one line, although its author meant it as a \
                paragraph of its own";
    let found = flush(json!([row(vec![button("New")]), list(2), text(long)]));
    assert_says(&found, &["the text \"A text that is", "status line"]);
    let column = json!({ "type": "column", "children": buttons(2) });
    let found = flush(json!([row(vec![column]), list(2)]));
    assert_says(&found, &["the button \"Button 2\" is too far down", "one line high"]);

    let menu = |label: &str| json!({ "type": "menu", "id": label, "label": label, "items": [] });
    let bar = row(vec![menu("File"), menu("Edit"), text(&"word ".repeat(12))]);
    assert_says(&of(json!([bar])), &["the menu \"Edit\" overlaps", "the menu bar needs"]);
}

#[test]
fn tabs_tables_and_pictures_can_be_too_wide() {
    let labels = vec!["Transactions"; 8];
    let tabs = json!({ "type": "tabs", "id": "t", "labels": labels, "children": [] });
    assert_says(&of(json!([tabs])), &["the tab \"Transactions\"", "cut off", "the Tabs need"]);
    let headers = vec!["Description"; 8];
    let table = json!({ "type": "table", "id": "t", "headers": headers, "rows": [] });
    assert_says(
        &of(json!([table])),
        &["column \"Description\" of the table \"t\"", "8 columns in"],
    );
    let picture = json!({ "type": "bitmap_box", "w": 900, "h": 2, "pixels": [] });
    assert_says(&of(json!([picture])), &["a picture is cut off at the right"]);

    let table = json!({ "type": "table", "id": "t", "headers": ["A"], "rows": [["1"]] });
    let split = json!({ "type": "split_pane", "ratio": 0.6, "left": table, "right": button("B") });
    assert_says(&flush(json!([split])), &["the right side of a SplitPane is left out"]);
}

#[test]
fn a_problem_in_another_theme_has_its_name() {
    // In Windows 95 the page of the tabs has a frame, which takes some of the width.
    let picture = json!({ "type": "bitmap_box", "w": 440, "h": 2, "pixels": [] });
    let tabs = json!({ "type": "tabs", "id": "t", "labels": ["A"], "children": [picture] });
    assert_says(&of(json!([tabs])), &["in the theme Windows 95, a picture is cut off"]);
    // What is wrong in both is said once.
    let found = of(json!([row(buttons(8))]));
    assert!(found.len() == 1 && !found[0].starts_with("in the theme"), "{found:?}");
}

#[test]
fn what_scrolls_or_wraps_is_fine() {
    let words = "some words that go on ".repeat(60);
    let scroll = json!({ "type": "scroll", "id": "s", "children": [
        text(&words), row(vec![text("a"), button("Go")]), { "type": "column", "children": buttons(20) }
    ] });
    let editor = json!({ "type": "input", "id": "e", "rows": 4, "value": words });
    let field = json!({ "type": "input", "id": "f", "value": words });
    let flow = json!({ "type": "flow", "children": buttons(20) });
    let terminal = json!({ "type": "terminal", "id": "t", "lines": [{ "text": words }] });
    let days: Vec<_> = (1..=31).map(|day| button(&day.to_string())).collect();
    let month = json!({ "type": "grid", "cols": 7, "gap": 4, "children": days });
    let address = text(&format!("https://example.com/{}", "a/long/way/".repeat(20)));
    let chinese = text(&"鮭魚很好吃".repeat(30));
    for child in [scroll, editor, field, flow, terminal, month, address, chinese, list(90)] {
        let in_window = of(json!([child.clone(), row(vec![button("Save")])]));
        assert!(in_window.is_empty(), "{in_window:?}");
        let flush = flush(json!([child]));
        assert!(flush.is_empty(), "{flush:?}");
    }
}

#[test]
fn odd_views_do_no_harm() {
    assert!(fit_check()(&UiNode::Separator).is_empty());
    let mut deep = json!({ "type": "button", "id": "b", "label": "B" });
    for level in 0..50 {
        let kind = ["row", "column", "group", "tabs", "flow", "grid"][level % 6];
        let child = json!([deep]);
        deep = json!({ "type": kind, "id": "", "label": "", "labels": ["A"], "cols": 1, "children": child });
    }
    let huge = json!({ "type": "grid", "cols": 65535, "gap": 65535, "children": [text("a"), button("b")] });
    let menu = json!({ "type": "menu", "id": "m", "label": "m", "items": [] });
    for size in [i32::MIN, -1, 0, 1, i32::MAX] {
        for flush in [false, true] {
            for child in [
                json!([]),
                json!([deep]),
                nasty::nasty_children(),
                json!([huge]),
                json!([row(vec![menu.clone()])]),
            ] {
                let found = check(json!({
                    "type": "window", "title": "", "x": size, "y": size, "w": size, "h": size,
                    "flush": flush, "children": child
                }));
                assert!(found.len() <= 18, "{found:#?}");
            }
        }
    }
}

#[test]
fn a_feed_needs_room_for_its_texts() {
    let feed = json!({ "type": "feed", "id": "f", "rows": [{ "title": "A", "note": "13:41" }] });
    assert!(flush(json!([feed])).is_empty());
    let found = flush(json!([{ "type": "split_pane", "ratio": 0.8,
        "left": text("a"), "right": feed }]));
    assert_says(&found, &["feed"]);
}

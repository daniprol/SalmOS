//! What counts as new, changed and removed.

use serde_json::{Value, json};

use super::*;

fn window(children: Value) -> UiNode {
    serde_json::from_value(json!({ "type": "window", "title": "Trip", "children": children }))
        .unwrap()
}

fn text(content: &str) -> Value {
    json!({ "type": "text", "content": content })
}

fn button(id: &str, label: &str) -> Value {
    json!({ "type": "button", "id": id, "label": label })
}

fn row(children: Value) -> Value {
    json!({ "type": "row", "children": children })
}

fn table(headers: &[&str], cells: &[&str]) -> Value {
    json!({ "type": "table", "id": "days", "headers": headers, "rows": [cells] })
}

/// The ways to the parts, and how many are new, changed and removed.
fn compare(before: Value, after: Value) -> (Vec<Vec<usize>>, [usize; 3]) {
    let found = difference(&window(before), &window(after));
    let counts = [found.new, found.changed, found.removed];
    (found.parts.into_iter().map(|part| part.path).collect(), counts)
}

#[test]
fn a_new_button_is_new_and_what_it_pushes_aside_is_not() {
    let before = json!([text("Plan"), row(json!([button("add", "Add")])), text("Notes")]);
    let more = row(json!([button("sort", "Sort"), button("add", "Add")]));
    let after = json!([text("Plan"), more, text("Notes")]);
    assert_eq!(compare(before.clone(), after), (vec![vec![1, 0]], [1, 0, 0]));
    assert_eq!(compare(before.clone(), before), (vec![], [0, 0, 0]));
}

#[test]
fn a_row_in_which_all_is_new_is_one_part() {
    let before = json!([text("Plan"), text("Notes")]);
    let new = row(json!([text("Budget"), button("pay", "Pay"), row(json!([text("Left")]))]));
    let after = json!([text("Plan"), new, text("Notes")]);
    assert_eq!(compare(before, after), (vec![vec![1]], [1, 0, 0]));
}

#[test]
fn another_label_is_a_change_and_another_id_is_another_button() {
    let before = json!([text("Total: 3"), button("add", "Add"), button("old", "Old")]);
    let after = json!([text("Total: 4 of 9"), button("add", "Add a day"), button("new", "New")]);
    assert_eq!(compare(before, after), (vec![vec![0], vec![1], vec![2]], [1, 2, 1]));
}

#[test]
fn what_is_at_another_place_or_in_another_row_is_as_before() {
    let before = json!([button("a", "A"), button("b", "B"), text("Notes")]);
    let after = json!([text("Notes"), row(json!([button("b", "B"), button("a", "A")]))]);
    assert_eq!(compare(before, after), (vec![], [0, 0, 0]));
}

#[test]
fn only_the_new_column_of_a_table_is_new() {
    let before = window(json!([table(&["Day", "Place"], &["1", "Lugo"])]));
    let after = window(json!([table(&["Day", "Cost", "Place"], &["1", "20", "Lugo"])]));
    let found = difference(&before, &after);
    assert_eq!(found.parts, [OutlinedPart { path: vec![0], column: Some(1) }]);
    assert_eq!((found.new, found.changed), (1, 0));
    let fewer = difference(&after, &before);
    assert_eq!(fewer.parts, [OutlinedPart { path: vec![0], column: None }]);
    assert_eq!((fewer.new, fewer.changed), (0, 1));
}

#[test]
fn what_was_together_is_removed_once() {
    let before = json!([text("A"), text("Budget"), button("pay", "Pay"), text("B"), text("C")]);
    let after = json!([text("A"), text("B")]);
    assert_eq!(compare(before, after), (vec![], [0, 0, 2]));
}

#[test]
fn a_box_is_new_as_a_whole_and_an_old_one_only_where_it_changed() {
    let group =
        |label: &str, inside: Value| json!({ "type": "group", "label": label, "children": inside });
    let before = json!([group("Day 1", json!([text("Lugo")]))]);
    let more = json!([
        group("Day 1", json!([text("Lugo"), button("map", "Map")])),
        group("Day 2", json!([text("Vigo"), text("Boat")])),
    ]);
    assert_eq!(compare(before, more), (vec![vec![0, 1], vec![1]], [2, 0, 0]));
}

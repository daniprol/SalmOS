//! Tests of [`super::differences`], with the views of apps that nobody made for this.

use os_core::{ButtonKind, TextStyle};
use serde_json::{Value, json};

use super::super::things::things_in;
use super::*;

fn task(at: usize, label: &str, checked: bool) -> UiNode {
    let id = format!("toggle:{at}");
    let done = UiNode::Checkbox { id, label: label.into(), checked, done_style: true };
    let remove = UiNode::button(&format!("remove:{at}"), "Remove", ButtonKind::Quiet);
    UiNode::Row { gives: Default::default(), gap: None, children: vec![done, remove] }
}

fn todo(tasks: &[(&str, bool)]) -> (UiNode, Value) {
    let rows = tasks.iter().enumerate().map(|(at, (label, done))| task(at, label, *done));
    let done = tasks.iter().filter(|(_, done)| *done).count();
    let count = UiNode::text(format!("{done} of {} done", tasks.len()), TextStyle::Dim);
    let list = UiNode::Column { gap: None, children: rows.collect() };
    (UiNode::window("To-do", vec![list, count]), json!({ "tasks": tasks }))
}

fn compare(old: &(UiNode, Value), new: &(UiNode, Value)) -> Vec<Difference> {
    let model = Model::new(&old.1, &new.1);
    differences(&things_in(&old.0), &things_in(&new.0), &new.0, &model)
}

fn all_told(old: &(UiNode, Value), new: &(UiNode, Value)) -> Vec<String> {
    compare(old, new).iter().map(told).collect()
}

fn table(rows: &[[&str; 3]]) -> (UiNode, Value) {
    let table = UiNode::Table {
        id: "costs".into(),
        headers: ["Date", "Name", "Total"].map(String::from).to_vec(),
        rows: rows.iter().map(|row| row.map(String::from).to_vec()).collect(),
        icons: Vec::new(),
        tones: Vec::new(),
        tone_column: None,
        selected_index: None,
        selected: None,
        drops: Vec::new(),
        gives: Vec::new(),
    };
    (UiNode::window("Costs", vec![table]), json!({ "rows": rows }))
}

#[test]
fn new_tasks_have_a_mark_and_the_count_below_has_none() {
    let old = todo(&[("Buy milk", false)]);
    let new = todo(&[("Buy milk", false), ("Call Ana", false), ("Pay rent", false)]);
    let found = compare(&old, &new);
    assert_eq!(found.iter().map(told).collect::<Vec<_>>(), ["+Call Ana", "+Pay rent"]);
    // The whole row, with its button.
    assert_eq!((&found[0].thing.path[..], found[0].up), (&[0, 1, 0][..], 1));
}

#[test]
fn what_is_gone_changed_or_ticked_is_told() {
    let old = todo(&[("Buy milk", false), ("Pay 1,900 € to Ben", false), ("Call Ana", false)]);
    let new = todo(&[("Buy milk and bread", false), ("Call Ana", true)]);
    assert_eq!(
        all_told(&old, &new),
        ["+and bread", "-Pay 1,900 € to Ben", "It was not ticked>Call Ana"]
    );
}

#[test]
fn another_order_is_no_change() {
    let old = table(&[["1", "Ana", "5"], ["2", "Ben", "7"], ["3", "Eva", "9"]]);
    let new = table(&[["3", "Eva", "9"], ["2", "Ben", "7"], ["1", "Ana", "5"]]);
    assert!(all_told(&old, &new).is_empty());
}

#[test]
fn in_a_table_a_cell_has_its_own_mark() {
    let old = table(&[["2026-11-04", "Luna", "214.60"], ["2026-11-12", "Sol", ""]]);
    let new = table(&[
        ["2026-11-04", "Luna", "241.60"],
        ["2026-11-12", "Sol", "48.35"],
        ["2026-12-14", "Pino", "129.95"],
    ]);
    let found = compare(&old, &new);
    let all: Vec<String> = found.iter().map(told).collect();
    assert_eq!(all, ["214.60>241.60", "+48.35", "+2026-12-14 · Pino · 129.95"]);
    assert_eq!((found[0].thing.row, found[0].part), (Some(0), Some((2, 3))));
}

#[test]
fn another_page_is_no_change() {
    let page = |title: &str, words: &str| {
        let text = |it: &str| UiNode::text(it, TextStyle::Normal);
        let model = json!({
            "page": title,
            "notes": { "Shopping": "Eggs and flour", "Trip": "Train at nine" },
        });
        (UiNode::window("Notes", vec![text(title), text(words)]), model)
    };
    let (old, new) = (page("Shopping", "Eggs and flour"), page("Trip", "Train at nine"));
    // Its name is in the model once more, because that is the page.
    let all = all_told(&old, &new);
    assert!(!all.iter().any(|it| it.contains("Train")), "{all:?}");
}

#[test]
fn a_long_list_of_new_rows_is_one_mark() {
    let rows: Vec<[String; 3]> =
        (0..300).map(|at| [at.to_string(), format!("Name {at}"), format!("{at}.50")]).collect();
    let rows: Vec<[&str; 3]> = rows.iter().map(|row| [&*row[0], &*row[1], &*row[2]]).collect();
    let found = compare(&table(&rows[..100]), &table(&rows));
    assert_eq!((found.len(), found[0].count, found[0].thing.row), (1, 200, Some(100)));
}

#[test]
fn of_a_private_app_only_the_fields_count() {
    let letter = |subject: &str, words: &str| {
        let mut body = UiNode::input("text", words, "");
        if let UiNode::Input { rows, .. } = &mut body {
            *rows = 12;
        }
        let from = UiNode::text(format!("To {subject}"), TextStyle::Normal);
        UiNode::window("Mail", vec![from, UiNode::input("subject", subject, ""), body])
    };
    let old = letter("Offer", "Dear Ana,\nit costs 1,900 €.\nBye");
    let new = letter("Our offer", "Dear Ana,\nthank you for your call.\nBye");
    let found = differences(&things_in(&old), &things_in(&new), &new, &Model::private());
    let all: Vec<String> = found.iter().map(told).collect();
    assert_eq!(all, ["Offer>Our offer", "+thank you for your call.", "-it costs 1,900 €."]);
}

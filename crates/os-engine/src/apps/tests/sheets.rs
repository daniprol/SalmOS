//! Sheets, the way a person uses it, with real files.

use std::time::Duration;

use os_core::{Actor, Interaction, Message, UiNode};
use serde_json::{Value, json};

use super::{Desk, desk};

const BUDGET: &str = "what,cost\nrent,700\nfood,250\nfun,50\n";

/// Sheets with a table in it.
fn sheets() -> Desk {
    let mut desk = desk(&[("money/budget.csv", BUDGET), ("a.txt", "x.csv")]);
    desk.open("sheets");
    wait(&mut desk);
    assert_eq!(desk.items("sheets", "file"), ["money/budget.csv"]);
    desk.act("sheets", "file", Interaction::Open(0));
    desk
}

/// Looking for the files takes a moment.
fn wait(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

fn say(desk: &mut Desk, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(Actor::Human, "sheets", msg_type, payload)).unwrap();
}

/// The person selects cells, by lines and columns from 0.
fn select(desk: &mut Desk, from: (usize, usize), to: (usize, usize)) {
    let end = |(line, letter)| json!({ "line": line, "letter": letter });
    let selection = json!({ "from": end(from), "to": end(to) });
    let look = json!({ "id": "table", "first": 0, "count": 50, "selection": selection });
    say(desk, "os.look", look);
}

fn table(desk: &mut Desk) -> String {
    let window = desk.window("sheets");
    let Some(UiNode::Document { seen: Some(seen), .. }) = window.find("table") else {
        panic!("no table")
    };
    let lines: Vec<&str> = seen.lines.iter().map(|line| line.text.as_str()).collect();
    lines.join("\n")
}

fn formula(desk: &mut Desk) -> String {
    match desk.window("sheets").find("formula") {
        Some(UiNode::Input { value, .. }) => value.clone(),
        _ => panic!("no line for formulas"),
    }
}

#[test]
fn the_line_for_formulas_shows_and_changes_the_cell() {
    let mut desk = sheets();
    select(&mut desk, (1, 1), (1, 1));
    assert_eq!(formula(&mut desk), "700");
    desk.act("sheets", "formula", Interaction::Type("=B3*2".into()));
    assert_eq!(table(&mut desk), "what,cost\nrent,=B3*2\nfood,250\nfun,50\n");
    desk.act("sheets", "formula", Interaction::Submit("=B3*2".into()));
    desk.act("sheets", "formula", Interaction::Type("1,5".into()));
    select(&mut desk, (3, 0), (3, 0));
    assert_eq!(table(&mut desk), "what,cost\nrent,\"1,5\"\nfood,250\nfun,50\n");
    assert_eq!(formula(&mut desk), "fun");
    assert_eq!(desk.os.desktop().questions, []);
}

#[test]
fn rows_and_columns_come_and_go() {
    let mut desk = sheets();
    select(&mut desk, (1, 1), (2, 1));
    assert!(desk.text("sheets").contains("Sum: 950  ·  Average: 475  ·  Count: 2"));
    desk.click("sheets", "sum");
    assert_eq!(table(&mut desk), "what,cost\nrent,700\nfood,250\nfun,=SUM(B2:B3)\n");
    desk.act("sheets", "insert", Interaction::Pick(0));
    assert_eq!(table(&mut desk), "what,cost\n,\n,\nrent,700\nfood,250\nfun,=SUM(B4:B5)\n");
    desk.act("sheets", "insert", Interaction::Pick(2));
    desk.act("sheets", "remove", Interaction::Pick(0));
    assert_eq!(table(&mut desk), "what,,cost\nrent,,700\nfood,,250\nfun,,=SUM(C2:C3)\n");
    for _ in 0..4 {
        desk.os.undo().unwrap();
    }
    assert_eq!(table(&mut desk), BUDGET);
}

#[test]
fn a_chart_follows_its_cells() {
    let mut desk = sheets();
    select(&mut desk, (0, 0), (3, 1));
    desk.click("sheets", "chart");
    let chart = |desk: &mut Desk| {
        let mut found = None;
        let mut window = desk.window("sheets");
        window.each(&mut |node| {
            if let UiNode::Chart { values, labels, .. } = node {
                found = Some((values.clone(), labels.clone()));
            }
        });
        found.unwrap()
    };
    let labels = ["rent", "food", "fun"].map(String::from).to_vec();
    assert_eq!(chart(&mut desk), (vec![700.0, 250.0, 50.0], labels));
    select(&mut desk, (3, 1), (3, 1));
    desk.act("sheets", "formula", Interaction::Submit("90".into()));
    assert_eq!(chart(&mut desk).0, [700.0, 250.0, 90.0]);
    select(&mut desk, (0, 1), (0, 1));
    desk.click("sheets", "sort_up");
    assert_eq!(chart(&mut desk).0, [90.0, 250.0, 700.0]);
}

#[test]
fn words_are_found_and_replaced() {
    let mut desk = sheets();
    say(&mut desk, "replace", json!({}));
    desk.act("sheets", "find_words:1", Interaction::Type("f".into()));
    assert!(desk.text("sheets").contains("1 of 2"));
    desk.act("sheets", "find_with", Interaction::Type("F".into()));
    desk.click("sheets", "replace_one");
    assert_eq!(table(&mut desk), BUDGET.replace("food", "Food"));
    desk.click("sheets", "replace_all");
    assert_eq!(table(&mut desk), BUDGET.replace("food", "Food").replace("fun", "Fun"));
    desk.click("sheets", "find_close");
    assert!(desk.window("sheets").find("find_with").is_none());
}

#[test]
fn a_slider_changes_the_number_in_its_cell() {
    let mut desk = sheets();
    select(&mut desk, (1, 1), (1, 1));
    desk.click("sheets", "slider");
    let ends = |desk: &mut Desk| match desk.window("sheets").find("number") {
        Some(UiNode::Slider { value, min, max, step, .. }) => Some((*value, *min, *max, *step)),
        _ => None,
    };
    assert_eq!(ends(&mut desk), Some((700.0, 0.0, 1400.0, 10.0)));
    desk.act("sheets", "number", Interaction::Slide(910.0));
    assert_eq!(table(&mut desk), BUDGET.replace("700", "910"));
    assert_eq!(ends(&mut desk), Some((910.0, 0.0, 1400.0, 10.0)));
    select(&mut desk, (2, 1), (2, 1));
    assert_eq!(ends(&mut desk), None, "it belongs to the other cell");
    select(&mut desk, (0, 0), (0, 0));
    say(&mut desk, "slider", json!({}));
    assert_eq!(ends(&mut desk), None, "there is no number");
}

#[test]
fn a_new_table_never_replaces_a_file() {
    let mut desk = sheets();
    desk.click("sheets", "all_files");
    wait(&mut desk);
    desk.click("sheets", "new");
    let name = "name:1";
    desk.act("sheets", name, Interaction::Submit("Money/Budget.csv".into()));
    assert!(desk.text("sheets").contains("There is already something with this name"));
    desk.act("sheets", name, Interaction::Submit("trip.csv".into()));
    assert_eq!(table(&mut desk), "");
    desk.act("sheets", "formula", Interaction::Submit("5".into()));
    assert_eq!(table(&mut desk), "5\n");
}

#[test]
fn an_agent_changes_the_table_in_the_same_way() {
    let mut desk = sheets();
    let agent = |desk: &mut Desk, changes: Value| {
        let payload = json!({ "changes": changes });
        desk.os.dispatch(Message::new(Actor::Agent("run".into()), "sheets", "change", payload))
    };
    let put = json!({ "change": "put", "at": "A5", "text": "all\t=SUM(B2:B4)" });
    agent(&mut desk, json!([put, { "change": "insert", "at": "3" }])).unwrap();
    // The question shows the same rows as a diff.
    desk.answer("os.permit");
    assert_eq!(table(&mut desk), "what,cost\nrent,700\n,\nfood,250\nfun,50\nall,=SUM(B2:B5)\n");
    agent(&mut desk, json!([{ "change": "insert", "at": "nowhere" }])).unwrap();
    assert!(desk.text("sheets").contains("is not the name of cells"));
}

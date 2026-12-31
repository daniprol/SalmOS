//! The tool `hand_over`: an agent brings rows from one window to another, and writes none of them itself.

use std::collections::BTreeMap;
use std::sync::Mutex;

use os_core::ToolCall;

use super::handing::CLAIMS;
use super::mail_post::{MAIL, post_with};
use super::*;
use crate::harness::MockBrain;
use crate::harness::brains::Seen;
use crate::runtime::test_app::SharedStore;

const BILLS: &str =
    "Shop,Total,Day\nRuiz,\"1,385.00\",2026-12-03\nPaz,007,03/04/2026\nNúñez,12.5,\n";

fn give(from: (&str, &str), rows: &[usize], to: &str, names: &[(&str, &str)]) -> ToolCall {
    let names = names.iter().map(|(name, column)| (name.to_string(), column.to_string()));
    ToolCall::HandOver {
        from: from.0.into(),
        widget: from.1.into(),
        rows: rows.to_vec(),
        only: BTreeMap::new(),
        to: to.into(),
        names: names.collect::<BTreeMap<_, _>>(),
    }
}

fn done() -> Vec<ToolCall> {
    vec![ToolCall::Reply { text: "Done.".into() }]
}

fn desk_for(files: &[(&str, &str)], calls: Vec<ToolCall>) -> (Desk, Arc<Mutex<Seen>>) {
    let mut answers: Vec<_> = calls.into_iter().map(|call| vec![call]).collect();
    answers.push(done());
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    (desk_with(files, Some(Box::new(brain))), seen)
}

impl Desk {
    fn ask(&mut self, window: &str) {
        let ask =
            Message::new(Actor::Human, window, "os.ask", json!({ "prompt": "Bring them over" }));
        self.os.dispatch(ask).unwrap();
        self.wait();
    }
}

fn results(seen: &Mutex<Seen>) -> String {
    format!("{:?}", seen.lock().unwrap().requests.last().unwrap().history)
}

#[test]
fn rows_of_a_sheet_go_to_an_app_that_nobody_changed() {
    let sheet = ("sheets", "table");
    let calls =
        vec![give(sheet, &[], "claims", &[]), give(sheet, &[], "claims", &[("amount", "Total")])];
    let (mut desk, seen) = desk_for(&[("bills.csv", BILLS)], calls);
    desk.open_sheet("bills.csv");
    desk.start_app("claims", CLAIMS);
    desk.ask("claims");
    assert_eq!(
        desk.model("claims")["rows"],
        json!([
            ["Ruiz", "1,385.00", "2026-12-03"],
            ["Paz", "007", "03/04/2026"],
            ["Núñez", "12.5", ""]
        ])
    );
    let first = format!("{:?}", seen.lock().unwrap().requests[1].history);
    assert!(first.contains("the names don't fit") && first.contains("Total"), "{first}");
    desk.os("os.undo", json!({}));
    assert_eq!(desk.model("claims")["rows"], json!([]), "one step");
}

#[test]
fn a_file_needs_no_window_but_a_private_one_stays_closed() {
    let calls = vec![
        give((".env/keys.csv", ""), &[], "claims", &[]),
        give(("bills.csv", ""), &[4, 2], "claims", &[("amount", "Total")]),
    ];
    let files = [("bills.csv", BILLS), (".env/keys.csv", "Shop,Amount,Day\na,b,c\n")];
    let (mut desk, seen) = desk_for(&files, calls);
    desk.start_app("claims", CLAIMS);
    desk.ask("claims");
    let rows = json!([["Núñez", "12.5", ""], ["Ruiz", "1,385.00", "2026-12-03"]]);
    assert_eq!(desk.model("claims")["rows"], rows, "{}", results(&seen));
    assert!(results(&seen).contains("is private"), "{}", results(&seen));
}

#[test]
fn a_column_says_which_rows_and_names_may_be_turned_around() {
    let only = |name: &str, values: &[&str], names: &[(&str, &str)]| {
        let mut call = give(("bills.csv", ""), &[], "claims", names);
        let ToolCall::HandOver { only, .. } = &mut call else { unreachable!() };
        only.insert(name.into(), values.iter().map(|it| it.to_string()).collect());
        call
    };
    let calls = vec![
        only("Payed", &["x"], &[]),
        only("day", &["never"], &[]),
        only("day", &["", "03/04/2026"], &[("total", "Amount"), ("Shop", "shop")]),
    ];
    let (mut desk, seen) = desk_for(&[("bills.csv", BILLS)], calls);
    desk.start_app("claims", CLAIMS);
    desk.ask("claims");
    let rows = json!([["Paz", "007", "03/04/2026"], ["Núñez", "12.5", ""]]);
    let said = results(&seen);
    assert_eq!(desk.model("claims")["rows"], rows, "{said}");
    assert!(said.contains("have no `Payed`") && said.contains("`day` has: ["), "{said}");
}

#[test]
fn some_rows_become_tasks_with_one_question() {
    let (mut desk, _) =
        desk_for(&[("bills.csv", BILLS)], vec![give(("sheets", "table"), &[2, 4], "todo", &[])]);
    desk.open_sheet("bills.csv");
    desk.open("todo");
    desk.wait();
    desk.ask("todo");
    assert_eq!(desk.os.desktop().questions.len(), 1);
    desk.answer("os.permit");
    desk.wait();
    assert!(desk.os.desktop().questions.is_empty(), "one for all of them");
    let file = desk.file("todo.txt").unwrap();
    assert_eq!(file, "[ ] Ruiz, 1,385.00, 2026-12-03\n[ ] Núñez, 12.5\n");
    desk.os("os.undo", json!({}));
    desk.wait();
    assert_eq!(desk.model("todo")["tasks"], json!([]));
}

#[test]
fn rows_of_an_app_go_below_the_last_one_of_a_sheet() {
    let app = CLAIMS.replace(
        "{ rows = {} }",
        "{ rows = { { 'Say \"hi\"', '0012', '1/2' }, { 'a,b', '=SUM(A1)', 'x' } } }",
    );
    let (mut desk, seen) = desk_for(
        &[("bills.csv", "Day,Shop,Total\n2026-12-01,Ruiz,3\n")],
        vec![give(("claims", "rows"), &[], "sheets", &[("Total", "Amount")])],
    );
    desk.start_app("claims", &app);
    desk.open_sheet("bills.csv");
    desk.ask("sheets");
    if !desk.os.desktop().questions.is_empty() {
        desk.answer("os.permit");
        desk.wait();
    }
    let file = desk.file("bills.csv").unwrap();
    let rows =
        "Day,Shop,Total\n2026-12-01,Ruiz,3\n1/2,\"Say \"\"hi\"\"\",0012\nx,\"a,b\",=SUM(A1)\n";
    assert_eq!(file, rows, "{}", results(&seen));
}

#[test]
fn mail_gives_nothing_to_an_agent() {
    let mut answers = vec![vec![give((MAIL, "list"), &[0], "todo", &[])]];
    answers.push(done());
    let brain = MockBrain::new(answers);
    let seen = brain.seen();
    let mut post = post_with(&SharedStore::default(), Some(Box::new(brain)), |_| {});
    post.desk.open("todo");
    post.wait();
    post.desk.ask("todo");
    assert!(results(&seen).contains("only the person can move"), "{}", results(&seen));
    assert_eq!(post.desk.model("todo")["tasks"], json!([]));
}

#[test]
fn a_mistake_says_what_there_is() {
    let calls = vec![
        give(("claims", "row"), &[], "todo", &[]),
        give(("claims", "rows"), &[9], "todo", &[]),
    ];
    let (mut desk, seen) = desk_for(&[], calls);
    let app = CLAIMS.replace("{ rows = {} }", "{ rows = { { 'a', 'b', 'c' } } }");
    desk.start_app("claims", &app);
    desk.open("todo");
    desk.wait();
    desk.ask("todo");
    let all = format!("{:?}", seen.lock().unwrap().requests);
    assert!(all.contains("These widgets have some: rows") && all.contains("has 1 rows"), "{all}");
}

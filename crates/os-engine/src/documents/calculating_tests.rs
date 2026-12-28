//! Results of formulas on the screen. The calculator here only knows how to add two cells of the first column.

use std::sync::Arc;
use std::time::Duration;

use os_core::document::cells::cells_of;
use os_core::document::results::{Results, ShownCell, ShownKind};
use os_core::{Line, OsError, UiNode};
use serde_json::json;

use crate::runtime::test_app::TestDesk;

/// `=1+2` is the sum of `A1` and `A2`.
fn calculate(lines: &[Line]) -> Result<Results, OsError> {
    let rows: Vec<Vec<String>> = lines.iter().map(|line| cells_of(&line.text, ',')).collect();
    let number = |row: &str| -> Option<i64> {
        rows.get(row.parse::<usize>().ok()? - 1)?.first()?.parse().ok()
    };
    if lines.iter().any(|line| line.text.contains("=crash")) {
        return Err(OsError::Invalid("too long".into()));
    }
    let shown = |(column, cell): (usize, &String)| {
        let (a, b) = cell.strip_prefix('=')?.split_once('+')?;
        let text = (number(a)? + number(b)?).to_string();
        Some(ShownCell { column, text, kind: ShownKind::Number, exact: String::new() })
    };
    Ok(rows.iter().map(|row| row.iter().enumerate().filter_map(shown).collect()).collect())
}

fn desk(text: &str) -> TestDesk {
    let mut desk = TestDesk::new();
    desk.os.calculator = Some(Arc::new(calculate));
    desk.write("a.csv", text);
    desk.open("one");
    desk.person("one", "show", json!({ "path": "a.csv" }));
    desk
}

impl TestDesk {
    /// The results on the screen, with a sign between the rows.
    fn results(&mut self) -> String {
        let mut found = Vec::new();
        self.window("one").each(&mut |node| {
            if let UiNode::Document { seen: Some(seen), .. } = node {
                found.clone_from(&seen.results);
            }
        });
        let row = |row: &Vec<ShownCell>| row.iter().map(|it| it.text.clone()).collect::<String>();
        found.iter().map(row).collect::<Vec<_>>().join("|")
    }

    pub(super) fn waits(&mut self) {
        assert!(self.os.run_until_idle(Duration::from_secs(10)));
    }

    fn changes(&mut self, change: serde_json::Value) {
        let commands = json!([{ "cmd": "edit_document", "path": "a.csv", "table": [change] }]);
        self.person("one", "run", json!({ "commands": commands }));
    }
}

#[test]
fn results_are_new_after_every_change_and_stay_until_then() {
    let mut desk = desk("1,=1+2\n2\n=1+1x\n");
    assert_eq!(desk.results(), "", "nobody waits for them");
    desk.waits();
    assert_eq!(desk.results(), "3|||");
    desk.changes(json!({ "change": "put", "at": "A2", "text": "5" }));
    assert_eq!(desk.results(), "3|||");
    desk.waits();
    assert_eq!(desk.results(), "6|||");
    desk.changes(json!({ "change": "insert", "at": "1" }));
    assert_eq!(desk.results(), "|6|||", "a result goes along with its row");
}

#[test]
fn formulas_that_nobody_can_calculate_show_as_they_are() {
    let mut desk = desk("1,=1+2\n2");
    desk.waits();
    desk.changes(json!({ "change": "put", "at": "A2", "text": "=crash" }));
    desk.waits();
    assert_eq!(desk.results(), "");
    let error = desk.os.windows.get("one").and_then(|window| window.error.clone());
    assert_eq!(error.unwrap(), "The formulas in a.csv can't be calculated: invalid data: too long");
}

#[test]
fn an_agent_sees_what_the_formulas_come_to() {
    let mut desk = desk("1,=1+2\n2\n");
    let results = |desk: &mut TestDesk| {
        desk.os.inspect("one").unwrap()["widgets"]["children"][1]["results"].clone()
    };
    assert_eq!(results(&mut desk), "still being calculated, look again");
    desk.waits();
    assert_eq!(results(&mut desk), json!({ "B1": "3" }));
}

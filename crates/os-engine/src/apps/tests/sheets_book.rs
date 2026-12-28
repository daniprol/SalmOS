//! Sheets with a file that has several sheets, a chart and a comment. The file is just the lines of the document, so
//! nobody needs a real Excel file here.

use std::sync::Arc;
use std::time::Duration;

use os_core::document::cells::CELL;
use os_core::document::charts::{Chart, Series, lines_for};
use os_core::document::looks::{CellLook, CellMark, MOST_COLUMNS};
use os_core::{Actor, FileFormat, FileLines, Interaction, Line, LineKind, Message, UiNode};
use serde_json::{Value, json};

use super::{Desk, desk_from};

/// The words below the table, which are also with the cell itself.
const COMMENT: &str = r#""content":"Comment: Ann: is this right?""#;

fn format() -> FileFormat {
    FileFormat {
        endings: &["xlsx"],
        read: Arc::new(|bytes| {
            Ok(FileLines { lines: serde_json::from_slice(bytes)?, read_only: None })
        }),
        write: Arc::new(|_, lines| Ok(serde_json::to_vec(lines)?)),
        pictures: None,
        add_picture: None,
    }
}

/// Two sheets. The chart on the second one is about the first one, which has a comment on B2.
fn book() -> String {
    let line = |kind, text: &str| {
        let text = text.replace('|', &CELL.to_string());
        Line { kind, ..Line::from(&*text) }
    };
    let title = |name| {
        let look = CellLook::Origin(0);
        let cells = vec![CellMark { from: 0, to: MOST_COLUMNS, look }];
        Line { cells, ..line(LineKind::Sheet, name) }
    };
    let series = Series {
        has_bars: true,
        name: "Costs!$B$1".into(),
        labels: "Costs!$A$2:$A$3".into(),
        values: "Costs!$B$2:$B$3".into(),
    };
    let mut lines = lines_for(&Chart { name: "All costs".into(), series: vec![series] }, "Sum");
    lines.extend([title("Costs"), line(LineKind::Row, "what|cost")]);
    let look = CellLook::Comment("Ann: is this right?".into());
    let cells = vec![CellMark { from: 1, to: 2, look }];
    lines.push(Line { cells, ..line(LineKind::Row, "rent|700") });
    lines.push(line(LineKind::Row, "food|250"));
    lines.extend([title("Sum"), line(LineKind::Row, "about rent and food")]);
    serde_json::to_string(&lines).unwrap()
}

fn sheets() -> Desk {
    let mut desk = desk_from(&[("a.xlsx", &book())], |config| config.formats = vec![format()]);
    desk.open("sheets");
    wait(&mut desk);
    desk.act("sheets", "file", Interaction::Open(0));
    wait(&mut desk);
    desk
}

fn wait(desk: &mut Desk) {
    assert!(desk.os.run_until_idle(Duration::from_secs(20)));
}

fn say(desk: &mut Desk, msg_type: &str, payload: Value) {
    desk.os.dispatch(Message::new(Actor::Human, "sheets", msg_type, payload)).unwrap();
}

/// The person goes to one cell, by its line and column from 0.
fn select(desk: &mut Desk, line: usize, letter: usize) {
    let spot = json!({ "line": line, "letter": letter });
    let selection = json!({ "from": spot, "to": spot });
    let look = json!({ "id": "table", "first": 0, "count": 50, "selection": selection });
    say(desk, "os.look", look);
}

/// The values of all charts.
fn charts(desk: &mut Desk) -> Vec<Vec<f64>> {
    let mut found = Vec::new();
    desk.window("sheets").each(&mut |node| {
        if let UiNode::Chart { values, .. } = node {
            found.push(values.clone());
        }
    });
    found
}

/// The first line of the table.
fn start(desk: &mut Desk) -> String {
    let window = desk.window("sheets");
    let Some(UiNode::Document { seen: Some(seen), .. }) = window.find("table") else {
        panic!("no table")
    };
    seen.lines[0].text.clone()
}

#[test]
fn a_comment_shows_with_its_cell() {
    let mut desk = sheets();
    assert!(!desk.text("sheets").contains(COMMENT));
    select(&mut desk, 1, 1);
    assert!(desk.text("sheets").contains(COMMENT));
    // It goes along when its row moves, and the new row has none.
    say(&mut desk, "change", json!({ "changes": [{ "change": "insert", "at": "2" }] }));
    select(&mut desk, 1, 1);
    assert!(!desk.text("sheets").contains(COMMENT));
    select(&mut desk, 2, 1);
    assert!(desk.text("sheets").contains(COMMENT));
}

#[test]
fn the_charts_of_the_file_show_the_numbers_of_now() {
    let mut desk = sheets();
    assert!(charts(&mut desk).is_empty());
    say(&mut desk, "show_sheet", json!({ "name": "sum" }));
    assert_eq!(charts(&mut desk), [[700.0, 250.0]]);
    assert!(desk.text("sheets").contains("All costs"));
    let put = json!({ "change": "put", "at": "Costs!B3", "text": "-40" });
    say(&mut desk, "change", json!({ "changes": [{ "change": "insert", "at": "Costs!1" }] }));
    assert_eq!(charts(&mut desk), [[700.0, 250.0]]);
    say(&mut desk, "change", json!({ "changes": [put] }));
    assert_eq!(charts(&mut desk), [[-40.0, 250.0]]);
    desk.click("sheets", "file_charts");
    assert!(charts(&mut desk).is_empty());
}

#[test]
fn words_are_found_in_all_sheets_and_a_sheet_can_go() {
    let mut desk = sheets();
    say(&mut desk, "find", json!({ "value": "food" }));
    assert!(desk.text("sheets").contains("1 of 2"));
    assert_eq!(start(&mut desk), format!("what{CELL}cost"));
    desk.click("sheets", "find_next");
    assert!(desk.text("sheets").contains("2 of 2"));
    assert_eq!(start(&mut desk), "about rent and food");
    desk.act("sheets", "remove", Interaction::Pick(2));
    assert_eq!(start(&mut desk), format!("what{CELL}cost"));
    say(&mut desk, "delete_sheet", json!({}));
    assert!(desk.text("sheets").contains("a file needs a sheet that isn't hidden"));
    desk.os.undo().unwrap();
    // The app hears of it with the next event.
    select(&mut desk, 0, 0);
    say(&mut desk, "show_sheet", json!({ "name": "Sum" }));
    assert_eq!(start(&mut desk), "about rent and food");
}

//! CSV files as tables: what the widget gets, and what an agent and the clipboard get.

use os_core::{DocumentLook, UiNode};
use serde_json::{Value, json};

use super::Document;
use super::table::sheet_in;
use crate::runtime::test_app::TestDesk;

fn csv(rows: usize) -> String {
    let row = |row| match row {
        0 => "name;note;amount".into(),
        3 => "x;\"two\nlines\";1,5".into(),
        _ => format!("row {row};;{row}"),
    };
    (0..rows).map(row).collect::<Vec<String>>().join("\n")
}

#[test]
fn columns_are_as_wide_as_their_longest_line() {
    let document = Document::new("a.csv", &csv(5000), None);
    let shape = document.table_shape(&sheet_in(document.lines(), "").unwrap(), 0);
    assert_eq!((shape.separator, shape.widths), (';', vec![8, 5, 6]));
}

#[test]
fn a_part_of_a_table_begins_with_a_whole_row() {
    let document = Document::new("a.csv", &csv(2000), None);
    let table = document.table("").unwrap();
    assert_eq!([2, 3, 4, 5].map(|line| table.start_of_row(line).0), [2, 3, 3, 5]);
}

/// A window with a table in it.
fn desk(text: &str) -> TestDesk {
    let mut desk = TestDesk::new();
    desk.write("a.csv", text);
    desk.open("one");
    desk.person("one", "show", json!({ "path": "a.csv" }));
    desk
}

fn block(from: (usize, usize), to: (usize, usize)) -> Value {
    let spot = |(line, letter)| json!({ "line": line, "letter": letter });
    json!({ "from": spot(from), "to": spot(to) })
}

#[test]
fn whole_columns_are_copied_and_emptied_by_the_os() {
    let mut desk = desk(&csv(3000));
    let selection = block((3000, 0), (0, 0));
    let copy = json!({ "id": "doc", "selection": selection, "look": "table" });
    desk.person("one", "os.copy_lines", copy);
    let copied = desk.os.text_to_copy().unwrap();
    assert!(copied.starts_with("name\nrow 1\nrow 2\nx\nrow 4"), "{}", &copied[..40]);
    let put = json!({ "selection": selection, "text": "", "look": "table" });
    desk.person("one", "os.edit", json!({ "id": "doc", "version": 1, "steps": [], "put": put }));
    let mut first = String::new();
    desk.window("one").each(&mut |node| {
        if let UiNode::Document { seen: Some(seen), look: DocumentLook::Table, .. } = node {
            assert!(seen.table.is_some());
            first = seen.lines[..2].iter().map(|line| line.text.as_str()).collect();
        }
    });
    assert_eq!(first, ";note;amount;;1");
}

#[test]
fn an_agent_knows_which_cells_are_selected() {
    let mut desk = desk("a,b\n1,2\n3,4");
    let look = json!({ "id": "doc", "first": 0, "count": 3, "selection": block((1, 1), (2, 1)) });
    desk.person("one", "os.look", look);
    let widgets = desk.os.inspect("one").unwrap()["widgets"].to_string();
    for known in ["\"cells\":\"B2:B3\"", "\"selected\":\"2\\n4\""] {
        assert!(widgets.contains(known), "{known} in {widgets}");
    }
}

#[test]
fn an_app_knows_what_is_selected_and_reads_cells() {
    let mut desk = desk("name,amount\nana,1.5\n\"bob\nand co\",2\n");
    let look = json!({ "id": "doc", "first": 0, "count": 3, "selection": block((1, 1), (3, 1)) });
    desk.person("one", "os.look", look);
    let about = desk.result("one").1;
    assert_eq!(about["cells"], "B2:B3", "formulas count rows and not lines");
    assert_eq!(about["cell"], json!({ "name": "B3", "text": "2", "shown": "2" }));
    let numbers = json!({ "count": 2, "sum": 3.5, "average": 1.75, "min": 1.5, "max": 2.0 });
    assert_eq!(about["numbers"], numbers);
    let read = json!([{ "cmd": "read_cells", "path": "a.csv", "at": "A2:B3" }]);
    desk.person("one", "run", json!({ "commands": read }));
    let (name, payload) = desk.result("one");
    assert_eq!((name.as_str(), &payload["at"]), ("cells_read", &json!("A2:B3")));
    assert_eq!(payload["rows"], json!([["ana", 1.5], ["bob\nand co", 2]]));
}

#[test]
fn an_app_gets_a_day_as_words_and_a_whole_number_without_a_point() {
    let mut desk = desk("due,amount\n2026-12-29,3600\n2027-01-10 09:30,1e300\n19:30,'2026-12-29\n");
    let read = json!([{ "cmd": "read_cells", "path": "a.csv", "at": "A2:B4" }]);
    desk.person("one", "run", json!({ "commands": read }));
    let rows = desk.result("one").1["rows"].clone();
    let days = json!([["2026-12-29", 3600], ["2027-01-10 09:30", 1e300], ["19:30", "2026-12-29"]]);
    assert_eq!(rows, days);
}

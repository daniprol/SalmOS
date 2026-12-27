//! CSV files as tables: what the widget gets, and what an agent and the clipboard get.

use os_core::{DocumentLook, UiNode};
use serde_json::{Value, json};

use super::Document;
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
    let shape = Document::new("a.csv", &csv(5000), None).table_shape();
    assert_eq!((shape.separator, shape.widths), (';', vec![8, 5, 6]));
}

#[test]
fn a_part_of_a_table_begins_with_a_whole_row() {
    let document = Document::new("a.csv", &csv(2000), None);
    assert_eq!([2, 3, 4, 5].map(|line| document.start_of_row(line)), [2, 3, 3, 5]);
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

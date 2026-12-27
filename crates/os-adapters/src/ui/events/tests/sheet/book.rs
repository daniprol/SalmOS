//! A person works in a sheet of an Excel file, which has a place for looks, widths and large cells.

use os_core::document::cells::CELL;
use os_core::document::looks::{CellLook, CellMark};
use os_core::{LineKind, UiNode};

use super::*;

/// `|` stands between cells. The first two cells of the second row are one with those below them.
fn book() -> Person {
    let row = |text: &str| Line {
        kind: LineKind::Row,
        ..Line::from(&*text.replace('|', &CELL.to_string()))
    };
    let mut lines: Vec<Line> = ["a|b|c", "large||d", "||e", "f|g|h"].into_iter().map(row).collect();
    let mark = |from, to, look| CellMark { from, to, look };
    lines[1].cells = vec![mark(0, 2, CellLook::Merged(2)), mark(2, 3, CellLook::Bold)];
    let columns = vec![mark(0, 1, CellLook::Width(20)), mark(1, 2, CellLook::Width(5))];
    let table = TableShape { separator: CELL, first_row: 0, widths: vec![6, 6, 6], columns };
    let seen =
        Seen { total: lines.len(), lines, version: 1, table: Some(table), ..Seen::default() };
    let document = json!([{
        "type": "document", "id": "doc", "path": "a.xlsx", "sheet": "One", "look": "table", "seen": seen,
    }]);
    person(vec![window("budget", [40, 40, 700, 300], document)])
}

fn table_change(messages: &[Message]) -> Value {
    let message = messages.iter().find(|message| message.msg_type == "os.edit").unwrap();
    message.payload["table"][0].clone()
}

#[test]
fn several_cells_that_are_one_work_as_one() {
    let mut ana = book();
    let (inside, below) = (ana.cell_at(2, 1), ana.cell_at(3, 1));
    ana.clicks_at(inside.0, inside.1);
    assert_eq!(ana.cells(), "A2");
    let chosen = ana.sheet_part(|part| part.chosen_cells().unwrap());
    assert!(chosen.contains(inside.0, inside.1) && !chosen.contains(below.0, below.1));
    ana.hits(Key::Right, PLAIN);
    assert_eq!(ana.cells(), "C2");
    ana.hits(Key::Left, PLAIN);
    assert_eq!(ana.cells(), "A2");
    ana.hits(Key::Down, PLAIN);
    assert_eq!(ana.cells(), "A4");
    ana.hits(Key::Up, PLAIN);
    ana.writes("new");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!(ana.table().lines[1].text, format!("new{CELL}{CELL}d"));
    // The OS says why nothing can be written behind it.
    ana.controller.clipboard = "1\t2\t3".into();
    ana.hits(Key::Up, PLAIN);
    let messages = ana.does(Input::Key { key: Key::Char('v'), mods: CTRL });
    assert_eq!(messages[0].payload["put"]["text"], "1\t2\t3");
}

#[test]
fn keys_give_cells_a_look_and_take_it_away() {
    let mut ana = book();
    let bold =
        |ana: &mut Person| table_change(&ana.does(Input::Key { key: Key::Char('b'), mods: CTRL }));
    assert_eq!(bold(&mut ana), json!({ "change": "look", "at": "A1", "look": "bold" }));
    let at = ana.cell_at(1, 2);
    ana.clicks_at(at.0, at.1);
    let gone = json!({ "change": "look", "at": "C2", "look": "bold", "on": false });
    assert_eq!(bold(&mut ana), gone);
}

#[test]
fn the_file_keeps_the_width_of_a_column() {
    let mut ana = book();
    let edge = |ana: &mut Person| {
        ana.sheet_part(|part| {
            let sheet = part.sheet.as_ref().unwrap();
            (sheet.columns[0].0 + sheet.columns[0].1, sheet.heads.y + 4, sheet.columns[1].1)
        })
    };
    let (x, y, second) = edge(&mut ana);
    assert!(x > second * 3, "each column is as wide as the file says");
    ana.presses_mouse(x - 1, y);
    ana.moves(x + 99, y);
    let change = table_change(&ana.releases_mouse(x + 99, y));
    assert_eq!((&change["change"], &change["at"]), (&json!("width"), &json!("A:A")));
    let letters = change["letters"].as_u64().unwrap() as u32;
    assert!(letters > 25);
    assert_eq!(edge(&mut ana).0, x + 100, "until the OS has done it");
    ana.table().table.as_mut().unwrap().columns[0].look = CellLook::Width(letters);
    assert!((x + 90..x + 110).contains(&edge(&mut ana).0));
    ana.table().table.as_mut().unwrap().columns[0].look = CellLook::Width(20);
    assert_eq!(edge(&mut ana).0, x, "somebody has taken it back");
}

#[test]
fn each_sheet_keeps_its_place_and_the_app_hears_of_it() {
    let mut ana = book();
    ana.hits(Key::Down, PLAIN);
    let mut shows = |name: &str| {
        let window = &mut ana.desktop.windows[0];
        let UiNode::Window { children, .. } = window else { panic!("no window") };
        let UiNode::Document { sheet, .. } = &mut children[0] else { panic!("no document") };
        *sheet = name.into();
        let told = ana.does(Input::News);
        let told = told.iter().filter(|message| message.msg_type == "os.look").count();
        (ana.cells(), told)
    };
    assert_eq!(shows("Two"), ("A1".into(), 1));
    assert_eq!(shows("Two"), ("A1".into(), 0));
    assert_eq!(shows("One"), ("A2".into(), 1));
}

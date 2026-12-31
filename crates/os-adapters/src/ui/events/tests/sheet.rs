//! A person works in the cells of a CSV file. The test plays the OS.

mod book;

use os_core::document::results::{ShownCell, ShownKind};
use os_core::document::{lines_of, text_of};
use os_core::{Line, Seen, Step, TableShape};

use super::*;
use crate::ui::layout::{DocumentPart, Parts};

fn doc() -> WidgetKey {
    key("budget", "doc")
}

fn sheet(text: &str) -> Person {
    let lines = lines_of(text);
    let table =
        TableShape { separator: ',', first_row: 0, widths: vec![6, 6, 6], columns: Vec::new() };
    let seen =
        Seen { total: lines.len(), lines, version: 1, table: Some(table), ..Seen::default() };
    let document = json!([{ "type": "document", "id": "doc", "path": "a.csv", "look": "table", "seen": seen }]);
    person(vec![window("budget", [40, 40, 500, 300], document)])
}

impl Person {
    fn table(&mut self) -> &mut Seen {
        find::document_mut(&mut self.desktop.windows[0], "doc").unwrap()
    }

    /// The OS does what these messages say.
    fn os_does(&mut self, messages: &[Message]) {
        for message in messages.iter().filter(|message| message.msg_type == "os.edit") {
            let steps: Vec<Step> =
                serde_json::from_value(message.payload["steps"].clone()).unwrap();
            let seen = self.table();
            for step in &steps {
                assert!(seen.apply(step), "{step:?}");
                seen.version += 1;
            }
        }
    }

    fn does_all(&mut self, input: Input) {
        let messages = self.does(input);
        self.os_does(&messages);
    }

    fn hits(&mut self, key: Key, mods: Mods) {
        self.does_all(Input::Key { key, mods });
    }

    fn writes(&mut self, text: &str) {
        self.does_all(Input::Text(text.into()));
    }

    fn file(&mut self) -> String {
        text_of(&self.table().lines)
    }

    fn typed(&mut self) -> String {
        self.see(|controller, _, _| controller.view.cell.as_ref().unwrap().text.clone())
    }

    /// The name of the selected cells.
    fn cells(&mut self) -> String {
        let view = |controller: &mut Controller| controller.view.document("budget", "doc");
        self.see(|controller, _, _| view(controller).selection.block().name())
    }

    fn sheet_part<T>(&mut self, look: impl FnOnce(&DocumentPart) -> T) -> T {
        self.look_at(&doc(), |placed| match &placed.parts {
            Parts::Document(part) => look(part),
            _ => panic!("no document"),
        })
    }

    fn cell_at(&mut self, line: usize, column: usize) -> (i32, i32) {
        self.sheet_part(|part| {
            let row = part.rows.iter().find(|row| row.line == line).unwrap();
            let cell = part.sheet.as_ref().unwrap().cell(row, column).unwrap();
            (cell.x + 12, cell.y + 5)
        })
    }
}

const PLAIN: Mods = Mods { ctrl: false, shift: false, alt: false, meta: false };
const SHIFT: Mods = Mods { shift: true, ..PLAIN };
const CTRL: Mods = Mods { ctrl: true, ..PLAIN };

#[test]
fn a_letter_starts_a_new_text_and_enter_goes_down() {
    let mut ana = sheet("a,b,c\n1,2,3\n");
    ana.hits(Key::Right, PLAIN);
    ana.writes("x");
    ana.writes(", y");
    assert_eq!(ana.file(), "a,b,c\n1,2,3\n", "the person is not done yet");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("a,\"x, y\",c\n1,2,3\n", "B2"));
    ana.writes("5");
    ana.hits(Key::Tab, PLAIN);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("a,\"x, y\",c\n1,5,3\n", "C2"));
    ana.writes("wrong");
    ana.hits(Key::Escape, PLAIN);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("a,\"x, y\",c\n1,5,3\n", "C2"));
}

#[test]
fn arrows_leave_a_new_text_but_move_in_an_opened_cell() {
    let mut ana = sheet("one,two\n");
    ana.writes("1");
    ana.hits(Key::Right, PLAIN);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("1,two\n", "B1"));
    ana.hits(Key::F(2), PLAIN);
    ana.hits(Key::Left, PLAIN);
    ana.writes("_");
    ana.hits(Key::Home, PLAIN);
    ana.writes("<");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!(ana.file(), "1,<tw_o\n");
}

#[test]
fn there_is_room_below_the_last_row() {
    for (text, end) in [("a", ""), ("a\n", "\n")] {
        let mut ana = sheet(text);
        ana.hits(Key::Enter, PLAIN);
        assert_eq!((ana.file().as_str(), ana.cells().as_str()), (text, "A2"));
        ana.writes("b");
        ana.hits(Key::Enter, PLAIN);
        ana.hits(Key::Enter, PLAIN);
        ana.writes("d");
        ana.hits(Key::Enter, PLAIN);
        assert_eq!(ana.file(), format!("a\nb\n\nd{end}"));
        assert_eq!(ana.cells(), "A5");
    }
}

#[test]
fn blocks_are_copied_and_put_somewhere_else() {
    let mut ana = sheet("a,b,c\n1,2,3\n4,5,6\n");
    ana.hits(Key::Right, PLAIN);
    ana.hits(Key::Right, SHIFT);
    ana.hits(Key::Down, SHIFT);
    assert_eq!(ana.cells(), "B1:C2");
    ana.hits(Key::Char('x'), CTRL);
    assert_eq!(ana.see(|controller, _, _| controller.clipboard.clone()), "b\tc\n2\t3");
    assert_eq!(ana.file(), "a,,\n1,,\n4,5,6\n");
    ana.hits(Key::Down, CTRL);
    ana.hits(Key::Left, CTRL);
    ana.hits(Key::Char('v'), CTRL);
    assert_eq!(
        (ana.file().as_str(), ana.cells().as_str()),
        ("a,,\n1,,\n4,5,6\nb,c\n2,3\n", "A4:B5")
    );
}

#[test]
fn the_mouse_selects_cells_rows_and_columns() {
    let mut ana = sheet("a,b,c\n1,2,3\n4,5,6");
    let (from, to) = (ana.cell_at(0, 1), ana.cell_at(2, 2));
    ana.presses_mouse(from.0, from.1);
    ana.moves(to.0, to.1);
    ana.releases_mouse(to.0, to.1);
    assert_eq!(ana.cells(), "B1:C3");
    let (number, head) = ana.sheet_part(|part| {
        let heads = part.sheet.as_ref().unwrap().heads;
        ((part.numbers.x + 3, part.rows[1].rect.y + 3), heads.y + 3)
    });
    ana.waits();
    ana.clicks_at(number.0, number.1);
    assert!(ana.cells().starts_with("A2:"), "{}", ana.cells());
    ana.waits();
    ana.clicks_at(to.0, head);
    assert_eq!(ana.cells(), "C1:C3");
}

#[test]
fn a_click_elsewhere_keeps_what_was_typed() {
    let mut ana = sheet("a,b\n1,2\n");
    let (first, other) = (ana.cell_at(0, 0), ana.cell_at(1, 1));
    ana.clicks_at(first.0, first.1);
    ana.clicks_at(first.0, first.1);
    ana.writes("!");
    let messages = ana.presses_mouse(other.0, other.1);
    ana.os_does(&messages);
    ana.releases_mouse(other.0, other.1);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("a!,b\n1,2\n", "B2"));
}

#[test]
fn a_cell_moves_with_its_row_when_others_write() {
    let mut ana = sheet("a,b\n1,2\n");
    ana.hits(Key::Down, PLAIN);
    ana.hits(Key::Right, PLAIN);
    ana.writes("mine");
    let new = vec![Line::from("new,row")];
    assert!(ana.table().apply(&Step::Lines { at: 0, old: vec![], new }));
    let old = vec![Line::from("1,2")];
    let new = vec![Line::from("a longer text,2")];
    assert!(ana.table().apply(&Step::Lines { at: 2, old, new }));
    ana.does(Input::News);
    assert_eq!(ana.cells(), "B3");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!(ana.file(), "new,row\na,b\na longer text,mine\n");
}

#[test]
fn a_cell_with_two_lines_is_one_row() {
    let mut ana = sheet("a,\"b\nc\",d\ne,f\n");
    ana.sheet_part(|part| {
        let cells = &part.sheet.as_ref().unwrap().cells;
        let texts = cells[0].iter().flatten().map(|cell| &*cell.text);
        assert_eq!(texts.collect::<Vec<_>>(), ["a", "b\nc", "d"]);
        assert_eq!((part.rows[0].rect.h, part.rows[1].line), (part.row_h * 2, 2));
    });
    ana.hits(Key::Down, PLAIN);
    assert_eq!(ana.cells(), "A3");
    ana.hits(Key::Up, PLAIN);
    ana.hits(Key::Right, PLAIN);
    ana.hits(Key::F(2), PLAIN);
    ana.writes("!");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("a,\"b\nc!\",d\ne,f\n", "B3"));
}

#[test]
fn a_click_puts_the_name_of_a_cell_into_a_formula() {
    let mut ana = sheet("1,2,\n\"3\n\",4,\n5,6,");
    let (b1, b3, c1) = (ana.cell_at(0, 1), ana.cell_at(3, 1), ana.cell_at(0, 2));
    ana.clicks_at(c1.0, c1.1);
    ana.writes("=sum(");
    ana.clicks_at(b3.0, b3.1);
    // The second row has two lines, so the last one is the third.
    assert_eq!(ana.typed(), "=sum(B3");
    ana.waits();
    ana.presses_mouse(b1.0, b1.1);
    ana.moves(b3.0, b3.1);
    ana.releases_mouse(b3.0, b3.1);
    assert_eq!(ana.typed(), "=sum(B1:B3", "the last click counts");
    ana.writes(")");
    let messages = ana.presses_mouse(b1.0, b1.1);
    ana.os_does(&messages);
    assert_eq!(
        (ana.file().as_str(), ana.cells().as_str()),
        ("1,2,=sum(B1:B3)\n\"3\n\",4,\n5,6,", "B1")
    );
}

#[test]
fn a_copied_formula_is_about_the_cells_beside_it() {
    let mut ana = sheet("1,=A1*$A$1,\n2,,\n3,,\n");
    ana.hits(Key::Right, PLAIN);
    ana.hits(Key::Char('c'), CTRL);
    ana.hits(Key::Down, PLAIN);
    ana.hits(Key::Down, SHIFT);
    ana.hits(Key::Char('v'), CTRL);
    assert_eq!(ana.file(), "1,=A1*$A$1,\n2,=A2*$A$1,\n3,=A3*$A$1,\n");
    ana.hits(Key::Char('x'), CTRL);
    ana.hits(Key::Right, PLAIN);
    ana.hits(Key::Char('v'), CTRL);
    assert_eq!(ana.file(), "1,=A1*$A$1,\n2,,\n3,,=A2*$A$1\n,,=A3*$A$1\n");
}

#[test]
fn the_corner_and_ctrl_d_fill_other_cells() {
    let mut ana = sheet("1,,\n,,\n,,\n");
    let (first, third) = (ana.cell_at(0, 0), ana.cell_at(2, 0));
    ana.clicks_at(first.0, first.1);
    let handle = ana.sheet_part(|part| part.handle().unwrap());
    ana.presses_mouse(handle.x + 2, handle.y + 2);
    ana.moves(third.0 + 9, third.1);
    let messages = ana.releases_mouse(third.0 + 9, third.1);
    assert_sent(&messages[..1], &[r#"budget os.fill {"at":"A1:A3","from":"A1","id":"doc"}"#]);
    assert_eq!(ana.cells(), "A1:A3");
    let messages = ana.does(Input::Key { key: Key::Char('d'), mods: CTRL });
    let change = json!([{ "change": "fill", "at": "A1:A3", "from": "A1" }]);
    assert_eq!(messages[0].payload["table"], change);
}

#[test]
fn ctrl_e_fills_the_rest_also_while_somebody_writes_an_example() {
    let mut ana = sheet("tea,\nmilk,\n");
    ana.hits(Key::Right, PLAIN);
    ana.writes("drink");
    let messages = ana.does(Input::Key { key: Key::Char('e'), mods: CTRL });
    assert_eq!(messages[0].msg_type, "os.edit");
    assert_sent(&messages[1..], &[r#"budget os.fill {"at":"B1","id":"doc"}"#]);
    ana.os_does(&messages);
    assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("tea,drink\nmilk,\n", "B1"));
}

#[test]
fn the_edge_of_a_column_makes_it_wider() {
    let mut ana = sheet("a,b,c\n");
    let edge = |ana: &mut Person| {
        ana.sheet_part(|part| {
            let sheet = part.sheet.as_ref().unwrap();
            (sheet.columns[0].0 + sheet.columns[0].1, sheet.heads.y + 4)
        })
    };
    let (x, y) = edge(&mut ana);
    ana.presses_mouse(x - 1, y);
    ana.moves(x + 39, y);
    ana.releases_mouse(x + 39, y);
    assert_eq!(edge(&mut ana).0, x + 40);
    ana.waits();
    ana.clicks_at(x + 40, y);
    ana.clicks_at(x + 40, y);
    assert_eq!(edge(&mut ana).0, x);
}

#[test]
fn results_show_until_somebody_changes_their_cell() {
    let mut ana = sheet("1,=A1+1,=B1\n");
    let cell = |column: usize, text: &str| ShownCell {
        column,
        text: text.into(),
        kind: ShownKind::Number,
        exact: String::new(),
    };
    ana.table().results = vec![vec![cell(1, "2"), cell(2, "2")], Vec::new()];
    let shown = |ana: &mut Person| {
        ana.sheet_part(|part| {
            let cells = part.sheet.as_ref().unwrap().cells[0].clone().unwrap();
            cells.into_iter().map(|cell| cell.text).collect::<Vec<_>>()
        })
    };
    assert_eq!(shown(&mut ana), ["1", "2", "2"]);
    ana.hits(Key::Right, PLAIN);
    ana.hits(Key::F(2), PLAIN);
    assert_eq!(ana.typed(), "=A1+1");
    ana.writes("0");
    ana.hits(Key::Enter, PLAIN);
    assert_eq!(shown(&mut ana), ["1", "=A1+10", "2"]);
}

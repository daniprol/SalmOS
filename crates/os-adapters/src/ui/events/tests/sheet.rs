//! A person works in the cells of a CSV file. The test plays the OS.

use os_core::document::{lines_of, text_of};
use os_core::{Line, Seen, Step, TableShape};

use super::*;
use crate::ui::layout::{DocumentPart, Parts};

fn doc() -> WidgetKey {
    key("budget", "doc")
}

fn sheet(text: &str) -> Person {
    let lines = lines_of(text);
    let table = TableShape { separator: ',', widths: vec![6, 6, 6] };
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
fn enter_makes_a_new_row_below_the_last_one() {
    for text in ["a", "a\n"] {
        let mut ana = sheet(text);
        ana.hits(Key::Down, PLAIN);
        ana.hits(Key::Up, PLAIN);
        ana.writes("x");
        ana.hits(Key::Enter, PLAIN);
        assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("x\n", "A2"));
        ana.writes("y");
        ana.hits(Key::Enter, PLAIN);
        ana.writes("z");
        ana.hits(Key::Enter, PLAIN);
        assert_eq!((ana.file().as_str(), ana.cells().as_str()), ("x\ny\nz\n", "A4"));
        ana.hits(Key::Enter, PLAIN);
        assert_eq!(ana.file(), "x\ny\nz\n", "one empty row is enough");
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
        assert_eq!(cells[0].as_ref().unwrap(), &["a", "b\nc", "d"]);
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

//! A page of a Word file: tables, numbers, and pasting with looks.

use std::rc::Rc;

use os_core::document::cells::CELL;
use os_core::document::looks::{CellLook, CellMark, Side};
use os_core::{Align, LineKind, MarkLook};

use super::*;

fn page_of(lines: Vec<Line>) -> Person {
    let seen = Seen { total: lines.len(), lines, version: 1, is_rich: true, ..Seen::default() };
    let document = json!([{ "type": "document", "id": "doc", "path": "a.docx", "look": "page", "seen": seen }]);
    person(vec![window("code", [40, 40, 700, 500], document)])
}

fn row(text: &str) -> Line {
    Line { kind: LineKind::Row, ..Line::from(&*text.replace('|', &CELL.to_string())) }
}

impl Person {
    fn caret(&mut self) -> (usize, usize) {
        self.see(|controller, _, _| {
            let to = controller.view.document("code", "doc").selection.to;
            (to.line, to.letter)
        })
    }

    fn clicks_letter(&mut self, line: usize, letter: usize) {
        let (x, y) = self.letter_at(line, letter);
        self.clicks_at(x, y);
    }
}

#[test]
fn the_arrows_go_up_and_down_in_the_same_column() {
    let lines = vec!["above".into(), row("one|two|three"), row("four|five|six"), "below".into()];
    let mut ana = page_of(lines);
    let cells = ana.part(|part| {
        let cells = part.rows.iter().filter_map(|row| Some((row.line, row.cell?)));
        cells.collect::<Vec<_>>()
    });
    assert_eq!(cells.len(), 6);
    assert_eq!(cells[0].1.right(), cells[1].1.x, "they are beside each other");
    assert_eq!(cells[0].1.bottom(), cells[3].1.y, "and below each other");

    let (x, y) = (cells[1].1.x + 7, cells[1].1.y + cells[1].1.h / 2);
    ana.clicks_at(x, y);
    assert_eq!(ana.caret(), (1, 4), "before `two`");
    ana.presses(Key::Down);
    assert_eq!(ana.caret(), (2, 5), "before `five`");
    ana.presses(Key::Down);
    assert_eq!(ana.caret().0, 3);
    ana.presses(Key::Up);
    assert_eq!(ana.caret(), (2, 5));
    ana.presses(Key::Up);
    ana.presses(Key::Up);
    assert_eq!(ana.caret().0, 0);
}

#[test]
fn a_cell_has_the_width_and_the_side_that_its_file_says() {
    let mut line = row("a|b");
    let mark = |column, look| CellMark { from: column, to: column + 1, look };
    line.cells = vec![
        mark(0, CellLook::Width(10)),
        mark(1, CellLook::Width(30)),
        mark(1, CellLook::Side(Side::Right)),
    ];
    let mut ana = page_of(vec![line]);
    let (first, second, text) = ana.part(|part| {
        let cell = |at: usize| part.rows[at].cell.unwrap();
        (cell(0), cell(1), part.rows[1].rect)
    });
    assert!((first.w * 3 - second.w).abs() <= 3, "{first:?} {second:?}");
    assert!(text.x > second.x + second.w * 3 / 4, "at the end of its cell: {text:?}");
}

#[test]
fn lines_stand_at_their_side_of_the_page() {
    let at = |align| Line { align, ..Line::from("word") };
    let mut ana = page_of(vec![at(Align::Start), at(Align::Center), at(Align::End)]);
    let x = ana.part(|part| part.rows.iter().map(|row| row.rect.x).collect::<Vec<_>>());
    let steps = (x[1] - x[0], x[2] - x[1]);
    assert!(steps.0 > 50 && (steps.0 - steps.1).abs() <= 2, "{x:?}");
}

#[test]
fn lines_are_pasted_with_their_looks_and_cells_as_a_table() {
    let bold = |from, to| os_core::Mark { from, to, look: MarkLook::Bold };
    let line = Line { marks: vec![bold(0, 3)], ..Line::from("one two") };
    let mut ana = page_of(vec![line, "".into()]);
    ana.clicks_letter(0, 0);
    ana.presses_shift(Key::End);
    ana.presses_ctrl(Key::Char('c'));
    ana.clicks_letter(1, 0);
    ana.presses_ctrl(Key::Char('v'));
    let pasted = ana.see(|controller, desktop, _| {
        assert_eq!(controller.clipboard, "one two");
        match find::node(desktop, &doc()) {
            Some(UiNode::Document { seen: Some(seen), .. }) => seen.lines[1].clone(),
            _ => panic!("no document"),
        }
    });
    assert_eq!((pasted.text.as_str(), pasted.marks), ("one two", vec![bold(0, 3)]));

    ana.controller.clipboard = "a\tb\nc\td".into();
    ana.presses_ctrl(Key::Char('v'));
    let kinds = ana.see(|_, desktop, _| match find::node(desktop, &doc()) {
        Some(UiNode::Document { seen: Some(seen), .. }) => {
            seen.lines.iter().map(|line| line.kind).collect::<Vec<_>>()
        }
        _ => panic!("no document"),
    });
    assert_eq!(kinds.iter().filter(|kind| **kind == LineKind::Row).count(), 2, "{kinds:?}");
}

#[test]
fn the_rows_of_a_very_long_paragraph_keep_its_letters_once() {
    let mut ana = page_of(vec!["word ".repeat(2000).as_str().into()]);
    ana.part(|part| {
        assert!(part.rows.len() > 1);
        let first = part.rows[0].letters.as_ref().unwrap();
        let mut others = part.rows.iter().map(|row| row.letters.as_ref().unwrap());
        assert!(others.all(|it| Rc::ptr_eq(it, first)), "a copy for each row takes gigabytes");
    });
}

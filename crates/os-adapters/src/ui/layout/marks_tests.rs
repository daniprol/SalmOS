//! Where the marks are.

use os_core::{MarkPlace, WindowMarks};
use serde_json::{Value, json};

use super::*;
use crate::ui::hit::mark_at;
use crate::ui::layout::{ScreenLayout, layout_desktop};
use crate::ui::{Themes, ViewState};

type Place<'p> = (&'p [usize], Option<(usize, usize)>, Option<(usize, usize)>);

fn mark(id: u64, (path, rows, part): Place, kind: MarkKind) -> AgentMark {
    let place = MarkPlace { path: path.to_vec(), rows, part };
    AgentMark { id, place, kind, doubt: None, source: None, can_put_back: true }
}

fn gone(old: &str) -> MarkKind {
    MarkKind::Gone { old: old.into() }
}

fn desktop(children: Value, marks: Vec<AgentMark>) -> Desktop {
    let window = json!({ "type": "window", "id": "trip", "title": "Trip", "x": 40, "y": 40,
        "w": 400, "h": 300, "children": children });
    let mut desktop =
        Desktop { windows: vec![serde_json::from_value(window).unwrap()], ..Desktop::default() };
    desktop.marks.insert("trip".into(), WindowMarks { words: vec!["1 new".into()], marks });
    desktop
}

fn lay_out<'a>(desktop: &'a Desktop, theme: &Theme) -> ScreenLayout<'a> {
    layout_desktop(desktop, theme, &ViewState::default(), 960, 600)
}

fn days() -> Value {
    json!([{ "type": "table", "id": "days", "headers": ["Day", "Cost", "Place"],
        "rows": [["1", "20", "Lugo"], ["2", "35", "Vigo"], ["3", "12", "Noia"]] }])
}

#[test]
fn rows_and_cells_of_a_table_have_theirs_in_every_theme() {
    let mut cell = mark(2, (&[0], Some((2, 1)), Some((1, 2))), MarkKind::New);
    cell.doubt = Some("Look".into());
    let marks = vec![cell, mark(1, (&[0], Some((1, 2)), None), MarkKind::New)];
    let desktop = desktop(days(), marks);
    for theme in &Themes::built_in().all() {
        let layout = lay_out(&desktop, theme);
        let [rows, cell] = &layout.marks[..] else { panic!("{}", theme.id) };
        let table = layout.find("trip", "days").unwrap();
        let Parts::Rows(part) = &table.parts else { panic!("not a table") };
        assert_eq!(rows.areas, [part.rows[1].1.union(part.rows[2].1)], "{}", theme.id);
        let (row, area) = (part.rows[2].1, cell.areas[0]);
        assert!(area.intersect(row) == area && area.w < row.w, "{}: {area:?}", theme.id);
        let found = |rect: Rect| mark_at(&layout, rect.x + 2, rect.y + 2).map(|it| it.mark.id);
        assert_eq!((found(area), found(row)), (Some(2), Some(1)), "the doubt is on top");
        assert_eq!(found(part.rows[0].1), None);
    }
}

#[test]
fn what_is_gone_leaves_a_line_between_the_rows() {
    let desktop = desktop(
        days(),
        vec![
            mark(1, (&[0], Some((1, 0)), None), gone("9")),
            mark(2, (&[0], Some((3, 0)), None), gone("9")),
        ],
    );
    let layout = lay_out(&desktop, &Themes::built_in().find("upstream"));
    let Parts::Rows(part) = &layout.find("trip", "days").unwrap().parts else { panic!() };
    let y: Vec<i32> = layout.marks.iter().map(|it| it.areas[0].y).collect();
    assert_eq!(y, [part.rows[1].1.y - 1, part.rows[2].1.bottom() - 1]);
    assert!(layout.marks.iter().all(|it| it.shape == MarkShape::Line && it.says_something()));
}

#[test]
fn letters_in_an_input_go_on_in_the_next_line() {
    let line = "the kitchen is ready in three days and we call you before we come ".repeat(2);
    let text = format!("Dear Ana,\n{line}");
    let input = json!([{ "type": "input", "id": "body", "value": text, "rows": 6 }]);
    let marks = vec![
        mark(1, (&[0], Some((0, 1)), Some((5, 8))), MarkKind::New),
        mark(2, (&[0], Some((1, 1)), Some((4, 130))), MarkKind::New),
        mark(3, (&[0], Some((0, 1)), Some((9, 9))), gone(" Pepe")),
    ];
    let desktop = desktop(input, marks);
    for theme in &Themes::built_in().all() {
        let layout = lay_out(&desktop, theme);
        let Parts::TextArea(area) = &layout.find("trip", "body").unwrap().parts else { panic!() };
        let [ana, long, pepe] = &layout.marks[..] else { panic!("{}", theme.id) };
        assert_eq!(ana.areas[0].x, area.x + area.length("Dear ") - 1);
        assert!(long.areas.len() > 1, "{}: {:?}", theme.id, long.areas);
        assert_eq!(pepe.areas[0].x, area.x + area.length("Dear Ana,"));
        assert_eq!(pepe.old.as_ref().map(|(_, words)| &**words), Some("Pepe"), "{}", theme.id);
    }
}

#[test]
fn a_text_and_a_whole_widget_have_marks_and_what_is_not_there_has_none() {
    let words = json!([{ "type": "text", "content": "It costs 20 euros" },
        { "type": "button", "id": "pay", "label": "Pay" }]);
    let marks = vec![
        mark(1, (&[0], None, Some((9, 11))), MarkKind::Changed { old: "30".into() }),
        mark(2, (&[1], None, None), MarkKind::New),
        mark(3, (&[7], None, None), MarkKind::New),
    ];
    let desktop = desktop(words, marks);
    let layout = lay_out(&desktop, &Themes::built_in().find("upstream"));
    let [amount, button] = &layout.marks[..] else { panic!("{:?}", layout.marks) };
    let place = layout.find("trip", "pay").unwrap().rect;
    assert_eq!((amount.shape, amount.areas.len()), (MarkShape::Letters, 1));
    assert_eq!(button.areas[0].intersect(place), place);
    assert!(!button.says_something() && amount.says_something());
}

#[test]
fn new_rows_below_each_other_have_one_edge() {
    let place = |row| (&[0][..], Some((row, 1)), None);
    let marks = (0..3).map(|row| mark(row as u64, place(row), MarkKind::New)).collect();
    let desktop = desktop(days(), marks);
    let layout = lay_out(&desktop, &Themes::built_in().find("upstream"));
    assert_eq!((layout.marks.len(), joined(layout.marks.iter()).len()), (3, 1));
}

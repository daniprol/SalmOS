//! What each change does to the lines of a book with several sheets.

use os_core::document::cells::CELL;
use os_core::document::looks::{CellLook, CellMark, origin_of};
use os_core::{Line, LineKind};
use serde_json::{Value, json};

use super::changes::steps_for;

/// `|` stands between cells. A line with `#` is the title of a sheet, and one with `@` is a name.
fn book(text: &str) -> Vec<Line> {
    let line = |(at, text): (usize, &str)| {
        let (kind, text) = match (text.strip_prefix('#'), text.strip_prefix('@')) {
            (Some(title), _) => (LineKind::Sheet, title),
            (_, Some(name)) => (LineKind::Name, name),
            _ => (LineKind::Row, text),
        };
        let mark = |to, look| CellMark { from: 0, to, look };
        let cells = match kind {
            LineKind::Sheet => vec![mark(16_384, CellLook::Origin(0))],
            LineKind::Row if text.starts_with('*') => vec![mark(1, CellLook::Bold)],
            _ => Vec::new(),
        };
        let text = text.replace('|', &CELL.to_string());
        Line { kind, cells, origin: Some(at as u64), ..Line::from(&*text) }
    };
    text.lines().enumerate().map(line).collect()
}

const PRICES: &str = "@Rate|=Prices!$B$3|\n#Prices\n*Tea|3|=B2*Rate\n*Cake|4|=SUM(B1:B2)\n|5|\n#Sum\n=Prices!B2+A2\n1";

fn done(changes: Value) -> Result<Vec<Line>, String> {
    let mut lines = book(PRICES);
    let changes: Vec<_> = serde_json::from_value(changes).unwrap();
    let steps = steps_for(&lines, "", &Vec::new(), &changes).map_err(|it| it.to_string())?;
    steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
    let new = lines.clone();
    steps.iter().rev().for_each(|step| step.turned().apply(&mut lines).unwrap());
    assert_eq!(lines, book(PRICES), "and all of it can be taken back");
    Ok(new)
}

fn texts(changes: Value) -> Vec<String> {
    let lines = done(changes).unwrap();
    lines.iter().map(|line| line.text.replace(CELL, "|")).collect()
}

fn marks(line: &Line) -> Vec<(usize, usize, CellLook)> {
    line.cells.iter().map(|mark| (mark.from, mark.to, mark.look.clone())).collect()
}

#[test]
fn formulas_in_all_sheets_follow_a_new_row() {
    let lines = texts(json!([{ "change": "insert", "at": "2" }]));
    let rows = ["Prices", "*Tea|3|=B3*Rate", "", "*Cake|4|=SUM(B1:B3)", "|5|"];
    assert_eq!(lines[0], "Rate|=Prices!$B$4|");
    assert_eq!(lines[1..6], rows);
    assert_eq!(lines[6..], ["Sum", "=Prices!B3+A2", "1"]);
    // Cells of the other sheet have the same names, and stay.
    let lines = texts(json!([{ "change": "remove", "at": "Sum!2:2" }]));
    assert_eq!(lines[5..], ["Sum", "=Prices!B2+#REF!"]);
    assert_eq!(lines[2], "*Tea|3|=B2*Rate");
}

#[test]
fn new_rows_and_columns_look_like_those_before_them() {
    let lines = done(json!([
        { "change": "insert", "at": "2" }, { "change": "insert", "at": "B:B" },
    ]))
    .unwrap();
    assert_eq!((lines[3].kind, lines[3].origin), (LineKind::Row, None));
    assert_eq!(marks(&lines[3]), [(0, 2, CellLook::Bold)]);
    assert_eq!(lines[4].text.replace(CELL, "|"), "*Cake||4|=SUM(C1:C3)");
    let origins = [0, 1, 2].map(|column| origin_of(&lines[1].cells, column));
    assert_eq!(origins, [Some(0), None, Some(1)]);
}

#[test]
fn cells_can_look_different() {
    let lines = done(json!([
        { "change": "look", "at": "B1:C1", "look": "bold" },
        { "change": "look", "at": "A1", "look": "bold", "on": false },
        { "change": "look", "at": "Sum!B4", "look": { "ground": "#ff8800" } },
        { "change": "width", "at": "B", "letters": 30 },
    ]))
    .unwrap();
    assert_eq!(marks(&lines[2]), [(1, 3, CellLook::Bold)]);
    assert_eq!(marks(&lines[9]), [(1, 2, CellLook::Ground(0xff8800))], "there was no such row");
    assert!(marks(&lines[1]).contains(&(1, 2, CellLook::Width(30))));
    let wrong = json!([{ "change": "look", "at": "A1", "look": { "width": 3 } }]);
    assert!(done(wrong).is_err());
}

#[test]
fn large_cells_keep_their_size_and_only_the_first_words() {
    let merge = json!({ "change": "merge", "at": "A1:B2" });
    let lines = done(json!([merge])).unwrap();
    assert_eq!(lines[2].text.replace(CELL, "|"), "*Tea||=B2*Rate");
    assert_eq!(lines[3].text.replace(CELL, "|"), "||=SUM(B1:B2)");
    assert!(marks(&lines[2]).contains(&(0, 2, CellLook::Merged(2))));
    let more = json!([merge, { "change": "insert", "at": "2" }, { "change": "remove", "at": "1" }]);
    let lines = done(more).unwrap();
    assert!(marks(&lines[2]).contains(&(0, 2, CellLook::Merged(2))), "{:?}", lines[2]);
    let lines = done(json!([merge, { "change": "unmerge", "at": "B2" }])).unwrap();
    assert_eq!(marks(&lines[2]), [(0, 1, CellLook::Bold)]);
}

#[test]
fn sheets_get_other_names_and_new_ones_come() {
    let lines = texts(json!([
        { "change": "rename_sheet", "sheet": "prices", "name": "All prices" },
        { "change": "add_sheet", "name": "More" },
        { "change": "put", "at": "More!B1", "text": "='All prices'!B1" },
        { "change": "put", "at": "A1", "text": "x" },
    ]));
    assert_eq!(lines[..3], ["Rate|='All prices'!$B$3|", "All prices", "x|3|=B2*Rate"]);
    assert_eq!(lines[5..], ["Sum", "='All prices'!B2+A2", "1", "More", "|='All prices'!B1"]);
    let refused = |change: Value| done(json!([change])).unwrap_err();
    assert!(refused(json!({ "change": "add_sheet", "name": "SUM" })).contains("already"));
    assert!(refused(json!({ "change": "add_sheet", "name": "a/b" })).contains("a/b"));
    assert!(refused(json!({ "change": "put", "at": "No!A1", "text": "" })).contains("“No”"));
}

#[test]
fn looks_move_with_filled_and_sorted_cells() {
    let lines = done(json!([
        { "change": "put", "at": "A3", "text": "Bun" },
        { "change": "sort", "by": "A1", "at": "A1:C3" },
        { "change": "fill", "from": "A3", "at": "A3:A4" },
    ]))
    .unwrap();
    let names: Vec<String> =
        lines[2..6].iter().map(|line| line.text.chars().take(3).collect()).collect();
    assert_eq!(names, ["*Ca", "*Te", "Bun", "Bun"].map(String::from));
    let is_bold = |line: &Line| !line.cells.is_empty();
    assert_eq!([2, 3, 4, 5].map(|line| is_bold(&lines[line])), [true, true, false, false]);
    assert_eq!([2, 3, 4, 5].map(|line| lines[line].origin), [Some(2), Some(3), Some(4), None]);
}

#[test]
fn a_csv_file_has_no_looks() {
    let change = serde_json::from_value(json!({ "change": "add_sheet", "name": "x" })).unwrap();
    assert!(steps_for(&[Line::from("a,b")], "", &Vec::new(), &[change]).is_err());
}

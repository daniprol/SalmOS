//! Excel files that become lines, and lines that change them.

use os_core::document::cells::{CELL, with_cell, with_new_cells};
use os_core::document::looks::{CellLook, insert_cells, set_look, style_of};
use os_core::{Line, LineKind};
use os_xlsx::{Area, Calculator, Content, Look, Place, Step, blank, save};

use super::cells::calculate;
use super::reading::read;
use super::writing::write;

/// Two sheets: prices with a day and a total, and one that uses the total.
fn file() -> Vec<u8> {
    let set = |sheet: &str, at: &str, content| {
        let at = Place::parse(at).unwrap();
        Step::Set { sheet: sheet.into(), at, content }
    };
    let day = Look { format: Some("yyyy-mm-dd".into()), bold: true, ..Look::default() };
    let steps = [
        Step::AddSheet { name: "Sum".into() },
        set("Prices", "A1", Content::Text("Tea".into())),
        set("Prices", "B1", Content::Number(3.5)),
        set("Prices", "A2", Content::Text("two\nlines".into())),
        set("Prices", "B2", Content::Number(4.0)),
        Step::Look { sheet: "Prices".into(), at: Place::new(2, 0), look: day },
        set("Prices", "A3", Content::Number(46383.0)),
        set("Prices", "B4", Content::Formula("SUM(B1:B2)".into())),
        Step::Width { sheet: "Prices".into(), first: 0, last: 0, width: 24.0 },
        Step::Merge { sheet: "Prices".into(), area: Area::parse("A5:B6").unwrap() },
        set("Sum", "A1", Content::Formula("Prices!B4*2".into())),
    ];
    save(&blank("Prices").unwrap(), &steps, Calculator::Excel).unwrap().bytes
}

fn lines_of(file: &[u8]) -> Vec<Line> {
    read(file).unwrap().lines
}

/// The texts of the file after somebody has changed its lines, with `|` between cells.
fn after(change: impl Fn(&mut Vec<Line>)) -> Result<Vec<String>, String> {
    let mut lines = lines_of(&file());
    change(&mut lines);
    let new = write(&file(), &lines, Calculator::Excel).map_err(|error| error.to_string())?;
    Ok(lines_of(&new).iter().map(|line| line.text.replace(CELL, "|")).collect())
}

#[test]
fn a_book_is_a_list_of_sheets_with_their_rows() {
    let lines = lines_of(&file());
    let texts: Vec<String> = lines.iter().map(|line| line.text.replace(CELL, "|")).collect();
    let rows = ["Prices", "Tea|3.5", "two\u{2028}lines|4", "2026-12-27", "|=SUM(B1:B2)", "", ""];
    assert_eq!(texts, [&rows[..], &["Sum", "=Prices!B4*2"]].concat());
    assert_eq!((lines[0].kind, lines[1].kind), (LineKind::Sheet, LineKind::Row));
    assert_eq!((lines[3].origin, lines[8].origin), (Some(2), Some(0)));
    let style = style_of(&lines[3].cells, 0);
    assert_eq!((style.bold, style.format.as_deref()), (true, Some("yyyy-mm-dd")));
    assert!(lines[0].cells.iter().any(|mark| mark.look == CellLook::Width(24) && mark.to == 1));
    assert!(lines[5].cells.iter().any(|mark| mark.look == CellLook::Merged(2)));
}

#[test]
fn lines_without_a_change_are_the_same_file() {
    assert_eq!(write(&file(), &lines_of(&file()), Calculator::Excel).unwrap(), file());
}

#[test]
fn new_words_and_looks_come_into_the_file() {
    let mut lines = lines_of(&file());
    lines[1].text = with_cell(&lines[1].text, CELL, 1, "5%");
    lines[1].text = with_cell(&lines[1].text, CELL, 2, "=\"a  b\"&A1");
    set_look(&mut lines[2].cells, 0..2, &CellLook::Ground(0xff8800), true);
    set_look(&mut lines[0].cells, 1..3, &CellLook::Width(9), true);
    let new = lines_of(&write(&file(), &lines, Calculator::Excel).unwrap());
    assert_eq!(new[1].text.replace(CELL, "|"), "Tea|5%|=\"a  b\"&A1");
    assert_eq!(style_of(&new[1].cells, 1).format.as_deref(), Some("0%"));
    assert_eq!(style_of(&new[2].cells, 1).ground, Some(0xff8800));
    assert_eq!(new[0].cells, lines[0].cells);
}

#[test]
fn rows_and_columns_are_recognized_by_where_they_come_from() {
    let row = || Line { kind: LineKind::Row, ..Line::default() };
    // The OS changes the formulas with the row.
    let new = after(|lines| {
        lines.insert(2, row());
        lines[5].text = with_cell("", CELL, 1, "=SUM(B1:B3)");
        lines[9].text = "=Prices!B5*2".into();
        lines.remove(1);
        lines[4].text = with_cell("", CELL, 1, "=SUM(B1:B2)");
        lines[8].text = "=Prices!B4*2".into();
    });
    let rows = ["Prices", "", "two\u{2028}lines|4", "2026-12-27", "|=SUM(B1:B2)", "", ""];
    assert_eq!(new.unwrap(), [&rows[..], &["Sum", "=Prices!B4*2"]].concat());
    let new = after(|lines| {
        insert_cells(&mut lines[0].cells, 1, 1);
        for line in &mut lines[1..7] {
            line.text = with_new_cells(&line.text, CELL, 1, 1);
            insert_cells(&mut line.cells, 1, 1);
        }
        lines[4].text = with_cell("", CELL, 2, "=SUM(C1:C2)");
        lines[8].text = "=Prices!C4*2".into();
    });
    assert_eq!(new.unwrap()[4], "||=SUM(C1:C2)");
}

#[test]
fn sheets_can_come_and_have_other_names() {
    let new = after(|lines| {
        lines[0].text = "All prices".into();
        lines[8].text = "='All prices'!B4*2".into();
        lines.push(Line { kind: LineKind::Sheet, ..Line::from("More") });
        lines.push(Line { kind: LineKind::Row, ..Line::from("=1+1") });
    });
    assert_eq!(new.unwrap()[7..], ["Sum", "='All prices'!B4*2", "More", "=1+1"]);
    // What formulas say about a sheet that is gone comes from the engine, and has to be the same here.
    let gone = after(|lines| {
        lines.drain(..7);
        lines[1].text = "=#REF!*2".into();
    });
    assert_eq!(gone.unwrap(), ["Sum", "=#REF!*2"]);
    assert!(after(|lines| lines.rotate_left(7)).unwrap_err().contains("moved"));
}

#[test]
fn what_would_be_lost_is_not_saved() {
    // A cell below a larger one can have no words.
    let covered = after(|lines| lines[6].text = with_cell("", CELL, 1, "x"));
    assert!(covered.is_err(), "{covered:?}");
    assert!(read(b"no zip").is_err());
}

#[test]
fn formulas_know_the_other_sheets_and_the_names() {
    let mut lines = lines_of(&file());
    let name = ["Rate", "=Prices!$B$2", ""].join(&CELL.to_string());
    lines.insert(0, Line { kind: LineKind::Name, ..Line::from(&*name) });
    lines[9].text = with_cell(&lines[9].text, CELL, 1, "=Rate+1");
    let results = calculate(&lines, "UTC").unwrap();
    let shown = |line: usize| -> Vec<&str> {
        results[line].iter().map(|cell| cell.text.as_str()).collect()
    };
    assert_eq!((shown(5), shown(9)), (vec!["7.5"], vec!["15", "5"]));
    assert_eq!(shown(4), ["2026-12-27"], "a day in its own format");
}

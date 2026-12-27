//! Files come from strangers. A bad one is refused with a reason, and never fills the memory.

use super::*;
use crate::Whole;

fn number() -> Step {
    set("A1", Content::Number(1.0))
}

#[test]
fn what_is_no_excel_file_is_refused() {
    let no_workbook = zipped(&[("a.txt".into(), "a".into())]);
    let good = file("", &[]);
    for bytes in [&b""[..], b"PK\x03\x04", &no_workbook, &good[..good.len() / 2]] {
        assert!(matches!(refused(bytes, number()), Refused::Broken(_)));
    }
    assert!(matches!(
        refused(&good, Step::AddSheet { name: "Sales".into() }),
        Refused::SheetName(_)
    ));
    let step = Step::Set { sheet: "Nope".into(), at: Place::new(0, 0), content: Content::Empty };
    assert_eq!(refused(&good, step), Refused::NoSheet("Nope".into()));
}

#[test]
fn a_signed_file_stays_as_it_is() {
    let signed = file("", &[("_xmlsignatures/sig1.xml", "<a/>")]);
    assert_eq!(refused(&signed, number()), Refused::Signed);
}

#[test]
fn parts_that_programs_could_read_in_two_ways_are_refused() {
    let mut twice = relations(&[("worksheet", "worksheets/sheet1.xml"), ("worksheet", "a.xml")]);
    twice = twice.replace("rId2", "rId1");
    let own_xml = r#"<!DOCTYPE a [<!ENTITY b "c">]><worksheet><sheetData/></worksheet>"#;
    let cells = |cells: &str| sheet(cells, "");
    for (name, part) in [
        ("XL/Workbook.xml", "<workbook/>".into()),
        ("xl/_rels/workbook.xml.rels", twice),
        ("xl/worksheets/sheet1.xml", own_xml.into()),
        ("xl/worksheets/sheet1.xml", cells(r#"<row r="2"/><row r="1"/>"#)),
        ("xl/worksheets/sheet1.xml", cells(r#"<row r="1"><c r="B1"/><c r="A1"/></row>"#)),
        ("xl/worksheets/sheet1.xml", cells(r#"<row r="4294967296"/>"#)),
        ("xl/worksheets/sheet1.xml", cells(r#"<row r="1"><c r="XFE1"/></row>"#)),
        ("xl/worksheets/sheet1.xml", cells(r#"<row r="1"><c r="A1"><f>"#)),
    ] {
        let old = file("", &[(name, &part)]);
        assert!(matches!(refused(&old, number()), Refused::Broken(_)), "{name}: {part}");
    }
}

#[test]
fn a_small_file_can_not_become_a_huge_one() {
    let spaces = " ".repeat(300 * 1024 * 1024);
    let bomb = file("", &[("xl/media/image1.png", &spaces)]);
    assert_eq!(refused(&bomb, number()), Refused::TooLarge);
    let all = Area::parse("A1:XFD1048576").unwrap();
    let format = Step::Format { sheet: "Sales".into(), area: all, code: "0".into() };
    assert_eq!(refused(&file("", &[]), format), Refused::TooLarge);
}

#[test]
fn a_formula_for_many_cells_changes_only_as_a_whole() {
    let cells = r#"<row r="1"><c r="A1"><f t="array" ref="A1:A3">B1:B3</f><v>1</v></c></row>"#;
    let old = file(cells, &[]);
    for step in [set("A2", Content::Empty), remove(Axis::Rows, 1, 1), insert(Axis::Rows, 1, 1)] {
        assert_eq!(refused(&old, step), Refused::Cuts(Whole::Array));
    }
    has(&changed(&old, &[insert(Axis::Rows, 0, 1)]), r#"<f t="array" ref="A2:A4">B2:B4</f>"#);
}

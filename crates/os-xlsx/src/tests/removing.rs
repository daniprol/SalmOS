//! Sheets that go away.

use super::*;
use crate::Whole;
use crate::open;

const SECOND: &str = r#"<row r="1"><c r="A1"><f>Sales!A1+SUM(Sales!A:A)+Prices[Amount]+A2</f><v>3</v></c></row><row r="2"><c r="A2"><f>Sales!#REF!</f></c></row>"#;

fn gone(name: &str) -> Step {
    Step::RemoveSheet { name: name.into() }
}

/// `sheets` is what the workbook says about its sheets, and `more` comes behind that.
fn with_table(state: &str, more: &str) -> Vec<u8> {
    let sheets = format!(
        r#"<workbook {MAIN}><bookViews><workbookView activeTab="1"/></bookViews><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Other" sheetId="2" {state} r:id="rId2"/></sheets>{more}</workbook>"#
    );
    let table = format!(
        r#"<table {MAIN} id="1" name="Prices" displayName="Prices" ref="A1:A2"><tableColumns count="1"><tableColumn id="1" name="Amount"/></tableColumns></table>"#
    );
    let cells = r#"<row r="1"><c r="A1" t="str"><v>Amount</v></c></row><row r="2"><c r="A2"><v>1</v></c></row>"#;
    file(
        cells,
        &[
            ("xl/workbook.xml", &sheets),
            ("xl/worksheets/sheet2.xml", &sheet(SECOND, "")),
            ("xl/tables/table1.xml", &table),
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                &relations(&[("table", "../tables/table1.xml")]),
            ),
        ],
    )
}

#[test]
fn a_sheet_goes_with_its_parts_and_leaves_no_word_about_it() {
    let names = r#"<definedNames><definedName name="Best">Sales!$A$2</definedName><definedName name="Here" localSheetId="0">Sales!$A$1</definedName><definedName name="There" localSheetId="1">Other!$A$1</definedName></definedNames>"#;
    let new = saved(&with_table("", names), &[gone("sales")]).bytes;
    let package = Package::open(&new).unwrap();
    let left = package.names();
    assert!(
        !left.iter().any(|name| name.contains("sheet1") || name.contains("table1")),
        "{left:?}"
    );
    let second = part(&new, "xl/worksheets/sheet2.xml");
    has(&second, "<f>#REF!+SUM(#REF!)+#REF!+A2</f>");
    has(&second, r#"<c r="A2"><f>#REF!</f>"#);
    let workbook = part(&new, "xl/workbook.xml");
    has(&workbook, r#"<definedName name="Best">#REF!</definedName>"#);
    has(&workbook, r#"<definedName name="There" localSheetId="0">Other!$A$1</definedName>"#);
    has(&workbook, r#"activeTab="0""#);
    let all =
        [workbook, part(&new, "[Content_Types].xml"), part(&new, "xl/_rels/workbook.xml.rels")];
    for word in ["Sales", "Here", "sheet1.xml", "table1"] {
        assert!(!all.iter().any(|part| part.contains(word)), "{word} in {all:?}");
    }
    assert_eq!(open(&new).unwrap().sheets.len(), 1);
}

#[test]
fn a_sheet_stays_when_something_would_be_wrong_without_it() {
    assert_eq!(refused(&with_table(r#"state="hidden""#, ""), gone("Sales")), Refused::LastSheet);
    let many = sheet(r#"<row r="1"><c r="A1"><f>SUM(Sales:Other!A2)</f></c></row>"#, "");
    let many = file("", &[("xl/worksheets/sheet2.xml", &many)]);
    assert_eq!(refused(&many, gone("Sales")), Refused::Cuts(Whole::ManySheets));
    let pivot = [
        ("xl/worksheets/_rels/sheet1.xml.rels", &*relations(&[("pivotTable", "../pivot.xml")])),
        ("xl/pivot.xml", "<pivotTableDefinition/>"),
    ];
    assert_eq!(refused(&file("", &pivot), gone("Sales")), Refused::Cuts(Whole::Pivot));
    let macros = file("", &[("xl/vbaProject.bin", "")]);
    assert_eq!(refused(&macros, gone("Sales")), Refused::Unknown("macros".into()));
}

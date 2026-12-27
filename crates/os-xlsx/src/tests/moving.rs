//! Rows and columns that come and go, and sheets with a new name.

use super::*;
use crate::Whole;

const RULES: &str = r#"<autoFilter ref="A1:C4"/><mergeCells count="2"><mergeCell ref="A2:B2"/><mergeCell ref="A3:B3"/></mergeCells><conditionalFormatting sqref="B1:B4"><cfRule type="expression" priority="1"><formula>$A1&gt;$A$4</formula></cfRule></conditionalFormatting><hyperlinks><hyperlink ref="A4" location="Sales!B4" display="B4"/></hyperlinks><rowBreaks count="1"><brk id="3" max="9"/></rowBreaks>"#;

/// Three numbers, and their sum in A4.
const SUM: &str = r#"<row r="1" spans="1:1"><c r="A1"><v>1</v></c></row><row r="2"><c r="A2"><v>2</v></c></row><row r="3"><c r="A3"><v>3</v></c></row><row r="4"><c r="A4"><f>SUM(A1:A3)</f><v>6</v></c></row>"#;

fn with_rules() -> Vec<u8> {
    let other = format!(
        r#"<worksheet {MAIN}><sheetData><row r="1"><c r="A1"><f>Sales!A4+A4</f></c></row></sheetData></worksheet>"#
    );
    let workbook = format!(
        r#"<workbook {MAIN}><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Other" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="Total">Sales!$A$4</definedName></definedNames></workbook>"#
    );
    let sales = sheet(SUM, RULES);
    file(
        "",
        &[
            ("xl/worksheets/sheet1.xml", &sales),
            ("xl/worksheets/sheet2.xml", &other),
            ("xl/workbook.xml", &workbook),
        ],
    )
}

#[test]
fn new_rows_take_everything_along() {
    let new = save(&with_rules(), &[insert(Axis::Rows, 2, 2)], Calculator::Excel).unwrap().bytes;
    let xml = first_sheet(&new);
    has(&xml, r#"<row r="2"><c r="A2"><v>2</v></c></row><row r="5"><c r="A5"><v>3</v></c></row>"#);
    has(&xml, r#"<row r="6"><c r="A6"><f>SUM(A1:A5)</f></c></row>"#);
    has(&xml, r#"<autoFilter ref="A1:C6"/>"#);
    has(&xml, r#"<mergeCell ref="A2:B2"/><mergeCell ref="A5:B5"/>"#);
    has(&xml, r#"sqref="B1:B6"><cfRule type="expression" priority="1"><formula>$A1&gt;$A$6<"#);
    has(&xml, r#"<hyperlink ref="A6" location="Sales!B6" display="B4"/>"#);
    has(&xml, r#"<brk id="5" max="9"/>"#);
    // The same cells on another sheet stay.
    has(&part(&new, "xl/worksheets/sheet2.xml"), "<f>Sales!A6+A4</f>");
    has(&part(&new, "xl/workbook.xml"), ">Sales!$A$6</definedName>");
}

#[test]
fn what_is_gone_leaves_no_wrong_reference() {
    let new = save(&with_rules(), &[remove(Axis::Rows, 3, 1)], Calculator::Excel).unwrap().bytes;
    let xml = first_sheet(&new);
    assert!(!xml.contains("hyperlink"), "a list without anything breaks the file: {xml}");
    has(&xml, "<formula>$A1&gt;#REF!</formula>");
    has(&part(&new, "xl/worksheets/sheet2.xml"), "<f>Sales!#REF!+A4</f>");
    let xml = changed(&with_rules(), &[remove(Axis::Rows, 1, 2)]);
    has(&xml, r#"<row r="2"><c r="A2"><f>SUM(A1:A1)</f></c></row>"#);
    assert!(!xml.contains("mergeCell"));
}

#[test]
fn columns_move_too() {
    let xml = changed(&with_rules(), &[insert(Axis::Columns, 0, 1)]);
    has(&xml, r#"<row r="4"><c r="B4"><f>SUM(B1:B3)</f></c></row>"#);
    has(&xml, r#"sqref="C1:C4"><cfRule type="expression" priority="1"><formula>$B1&gt;$B$4<"#);
    has(&xml, r#"<brk id="3" max="9"/>"#);
}

#[test]
fn steps_come_one_after_the_other() {
    let steps = [
        insert(Axis::Rows, 0, 1),
        formula("B1", "SUM(A2:A4)"),
        remove(Axis::Rows, 1, 1),
        set("A1", Content::Number(9.0)),
    ];
    let xml = changed(&file(SUM, &[]), &steps);
    has(&xml, r#"<row r="1"><c r="A1"><v>9</v></c><c r="B1"><f>SUM(A2:A3)</f></c></row>"#);
}

#[test]
fn shared_formulas_get_their_own_text() {
    let cells = r#"<row r="1"><c r="B1"><f t="shared" ref="B1:B3" si="0">A1*2</f><v>2</v></c></row><row r="2"><c r="B2"><f t="shared" si="0"/><v>2</v></c></row><row r="3"><c r="B3"><f t="shared" si="0"/><v>2</v></c></row>"#;
    let xml = changed(&file(cells, &[]), &[insert(Axis::Rows, 1, 1)]);
    has(&xml, r#"<c r="B1"><f>A1*2</f></c></row><row r="3"><c r="B3"><f>A3*2</f></c></row>"#);
    // The first one has the formula for the others.
    let xml = changed(&file(cells, &[]), &[set("B1", Content::Empty)]);
    has(&xml, r#"<c r="B1"/></row><row r="2"><c r="B2"><f>A2*2</f>"#);
}

#[test]
fn a_new_name_goes_into_the_formulas() {
    let rename = Step::RenameSheet { from: "Sales".into(), to: "It's 2026".into() };
    let new = save(&with_rules(), &[rename], Calculator::Excel).unwrap().bytes;
    has(
        &part(&new, "xl/workbook.xml"),
        r#"<sheet name="It&apos;s 2026" sheetId="1" r:id="rId1"/>"#,
    );
    has(&part(&new, "xl/workbook.xml"), "$A$4</definedName>");
    has(&part(&new, "xl/worksheets/sheet2.xml"), "<f>&apos;It&apos;&apos;s 2026&apos;!A4+A4</f>");
    has(&first_sheet(&new), "<f>SUM(A1:A3)</f>");
}

fn with_drawing(kind: &str, inner: &str) -> Vec<u8> {
    let name = format!("xl/used/{kind}1.xml");
    let used = relations(&[(kind, &format!("../used/{kind}1.xml"))]);
    file(SUM, &[("xl/worksheets/_rels/sheet1.xml.rels", &used), (&name, inner)])
}

#[test]
fn pictures_and_charts_stay_at_their_cells() {
    let anchor = |from: u32, to: u32| {
        format!(
            "<d:wsDr xmlns:d=\"d\"><d:twoCellAnchor><d:from><d:col>1</d:col><d:colOff>5</d:colOff><d:row>{from}</d:row><d:rowOff>7</d:rowOff></d:from><d:to><d:col>3</d:col><d:colOff>5</d:colOff><d:row>{to}</d:row><d:rowOff>7</d:rowOff></d:to><d:pic/></d:twoCellAnchor></d:wsDr>"
        )
    };
    let old = with_drawing("drawing", &anchor(1, 5));
    let after =
        |step| part(&save(&old, &[step], Calculator::Excel).unwrap().bytes, "xl/used/drawing1.xml");
    assert_eq!(after(insert(Axis::Rows, 1, 2)), anchor(3, 7));
    assert_eq!(after(insert(Axis::Rows, 3, 2)), anchor(1, 7));
    assert_eq!(after(insert(Axis::Rows, 6, 2)), anchor(1, 5));
    assert_eq!(refused(&old, remove(Axis::Rows, 1, 5)), Refused::Cuts(Whole::Drawing));
}

#[test]
fn a_table_grows_and_keeps_its_header() {
    let cells = r#"<row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c><c r="B1" t="inlineStr"><is><t>Price</t></is></c></row><row r="2"><c r="B2"><v>5</v></c></row>"#;
    let table = r#"<table id="1" name="T" displayName="T" ref="A1:B2"><autoFilter ref="A1:B2"/><tableColumns count="2"><tableColumn id="1" name="Item"/><tableColumn id="2" name="Price"/></tableColumns></table>"#;
    let old = file(
        cells,
        &[
            (
                "xl/worksheets/_rels/sheet1.xml.rels",
                &relations(&[("table", "../tables/table1.xml")]),
            ),
            ("xl/tables/table1.xml", table),
        ],
    );
    let after = |step| {
        let new = save(&old, &[step], Calculator::Excel).unwrap().bytes;
        (first_sheet(&new), part(&new, "xl/tables/table1.xml"))
    };
    has(&after(insert(Axis::Rows, 1, 1)).1, r#"ref="A1:B3"><autoFilter ref="A1:B3"/>"#);
    let (sheet, table) = after(insert(Axis::Columns, 1, 1));
    has(&table, r#"<tableColumn id="1" name="Item"/><tableColumn id="3" name="Column1"/>"#);
    has(&sheet, "Column1");
    has(&after(set("B1", Content::Text("Cost".into()))).1, r#"id="2" name="Cost""#);
    let twice = set("B1", Content::Text("item".into()));
    for step in [twice, set("A1", Content::Empty), remove(Axis::Rows, 0, 1)] {
        assert_eq!(refused(&old, step), Refused::Cuts(Whole::Table));
    }
}

#[test]
fn a_reference_in_an_unknown_place_stops_the_change() {
    let old = file("", &[("xl/worksheets/sheet1.xml", &sheet(SUM, r#"<future cell="B2"/>"#))]);
    assert_eq!(refused(&old, insert(Axis::Rows, 0, 1)), Refused::Unknown("future cell".into()));
    has(&changed(&old, &[set("B1", Content::Number(1.0))]), r#"<future cell="B2"/>"#);
}

#[test]
fn nothing_falls_off_the_end() {
    let old = file(r#"<row r="1048576"><c r="A1048576"><v>1</v></c></row>"#, &[]);
    assert_eq!(refused(&old, insert(Axis::Rows, 0, 1)), Refused::NoRoom);
    assert_eq!(refused(&old, insert(Axis::Rows, 0, u32::MAX)), Refused::NoRoom);
    assert_eq!(refused(&old, remove(Axis::Columns, 16_380, 5)), Refused::NoRoom);
}

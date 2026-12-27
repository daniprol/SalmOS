//! What a screen gets of a file.

use super::*;
use crate::{Opened, open};

/// The cells of the first sheet, such as `A1 1`.
fn cells(opened: &Opened) -> Vec<String> {
    let words = |content: &Content| match content {
        Content::Empty => String::new(),
        Content::Number(number) => number.to_string(),
        Content::Text(text) => format!("'{text}"),
        Content::Bool(is_true) => is_true.to_string(),
        Content::Error(error) => error.clone(),
        Content::Formula(formula) => format!("={formula}"),
    };
    let cell = |cell: &crate::OpenCell| {
        let result = cell.result.as_ref().map(|result| format!(" -> {}", words(result)));
        format!("{} {}{}", cell.at, words(&cell.content), result.unwrap_or_default())
    };
    opened.sheets[0].cells.iter().map(cell).collect()
}

#[test]
fn every_kind_of_content_is_read() {
    let texts = format!(
        r#"<sst {MAIN}><si><t>one</t></si><si><r><t>two </t></r><r><rPr><b/></rPr><t>parts_x0007_</t></r><rPh><t>x</t></rPh></si></sst>"#
    );
    let row = r#"<row r="1"><c r="A1" t="s"><v>1</v></c><c><v>2</v></c><c r="D1" t="b"><v>1</v></c><c t="e"><v>#N/A</v></c>
        <c t="inlineStr"><is><t>in</t></is></c><c r="H1" s="1"/><c r="I1"/></row>
        <row r="3"><c r="A3"><f t="shared" ref="A3:A4" si="0">B1+1</f><v>3</v></c><c><f>_xlfn._xlws.SORT(A1)&amp;_xlfn.CONCAT(1)</f></c></row>
        <row r="4"><c r="A4"><f t="shared" si="0"/><v>4</v></c></row>"#;
    let kind = [
        ("worksheet", "worksheets/sheet1.xml"),
        ("worksheet", "worksheets/sheet2.xml"),
        ("styles", "styles.xml"),
        ("sharedStrings", "texts.xml"),
    ];
    let file =
        file(row, &[("xl/texts.xml", &texts), ("xl/_rels/workbook.xml.rels", &relations(&kind))]);
    let opened = open(&file).unwrap();
    let expected = [
        "A1 'two parts\u{7}",
        "B1 2",
        "D1 true",
        "E1 #N/A",
        "F1 'in",
        "H1 ",
        "A3 =B1+1 -> 3",
        "B3 =SORT(A1)&CONCAT(1) -> ",
        "A4 =B2+1 -> 4",
    ];
    assert_eq!(cells(&opened), expected);
    assert_eq!(opened.sheets[1].name, "Other");
    assert_eq!(opened.looks[1].format.as_deref(), Some("mm-dd-yy"));
}

#[test]
fn a_saved_file_is_read_as_it_was_meant() {
    let long = "a\nb\t_x0041_ <&> \u{7}";
    let steps = [
        set("A1", Content::Text(long.into())),
        set("B2", Content::Number(-0.1)),
        formula("C3", "SUM(B2,1)"),
        formula("D4", "IFNA(1,2)"),
    ];
    let opened = open(&saved(&file("", &[]), &steps).bytes).unwrap();
    let first = format!("A1 '{long}");
    assert_eq!(cells(&opened), [&first, "B2 -0.1", "C3 =SUM(B2,1) -> 0.9", "D4 =IFNA(1,2) -> 1"]);
}

#[test]
fn names_and_the_parts_of_a_sheet_are_read() {
    let workbook = format!(
        r#"<workbook {MAIN}><workbookPr date1904="1"/><sheets><sheet name="Sales" sheetId="1" r:id="rId1"/><sheet name="Other" state="hidden" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="Rate" localSheetId="1">Sales!$A$1</definedName></definedNames></workbook>"#
    );
    let sheet = format!(
        r#"<worksheet {MAIN}><sheetViews><sheetView><pane ySplit="2" state="frozen"/></sheetView></sheetViews><cols><col min="2" max="3" width="20.5" hidden="1"/></cols><sheetData/><mergeCells><mergeCell ref="A1:B2"/></mergeCells></worksheet>"#
    );
    let file = file("", &[("xl/workbook.xml", &workbook), ("xl/worksheets/sheet1.xml", &sheet)]);
    let opened = open(&file).unwrap();
    let [first, second] = &opened.sheets[..] else { panic!() };
    assert!(opened.is_from_1904 && second.is_hidden && !first.is_hidden);
    assert_eq!((first.frozen, &*first.merged), (Place::new(2, 0), &[area("A1:B2")][..]));
    let columns = &first.columns[0];
    assert_eq!((columns.first, columns.last, columns.width), (1, 2, Some(20.5)));
    assert_eq!((opened.names[0].sheet, &*opened.names[0].formula), (Some(1), "Sales!$A$1"));
}

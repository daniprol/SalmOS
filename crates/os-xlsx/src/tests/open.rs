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

#[test]
fn comments_are_read_with_their_answers() {
    let old = format!(
        r#"<comments {MAIN}><commentList><comment ref="B2"><text><r><t>Ann:</t></r><r><t xml:space="preserve">
why?</t></r></text></comment><comment ref="C3"><text><t>[Threaded comment] too old</t></text></comment></commentList></comments>"#
    );
    let new = r#"<ThreadedComments><threadedComment ref="C3" personId="{1}"><text>Is it &lt; 5?</text></threadedComment><threadedComment ref="C3" personId="{2}" parentId="x"><text>Yes</text></threadedComment></ThreadedComments>"#;
    let people = r#"<personList><person displayName="Ann" id="{1}"/></personList>"#;
    let workbook = [
        ("worksheet", "worksheets/sheet1.xml"),
        ("worksheet", "worksheets/sheet2.xml"),
        ("styles", "styles.xml"),
        ("person", "persons/person.xml"),
    ];
    let sheet = [("comments", "../comments1.xml"), ("threadedComment", "../talk.xml")];
    let parts = [
        ("xl/_rels/workbook.xml.rels", &*relations(&workbook)),
        ("xl/worksheets/_rels/sheet1.xml.rels", &*relations(&sheet)),
        ("xl/comments1.xml", &*old),
        ("xl/talk.xml", new),
        ("xl/persons/person.xml", people),
    ];
    let opened = open(&file("", &parts)).unwrap();
    let comments: Vec<_> = opened.sheets[0].comments.iter().collect();
    let expected = [
        (Place::new(1, 1), "Ann:\nwhy?".to_string()),
        (Place::new(2, 2), "Ann: Is it < 5?\nYes".to_string()),
    ];
    assert_eq!(comments, expected.iter().map(|(at, text)| (at, text)).collect::<Vec<_>>());
}

#[test]
fn charts_say_which_cells_they_are_about() {
    let ns = r#"xmlns:c="c" xmlns:a="a" xmlns:r="r""#;
    let drawing = format!(
        r#"<wsDr {ns}><graphicFrame><cNvPr id="2" name="Chart 1"/><c:chart r:id="rId1"/></graphicFrame>
        <graphicFrame><cNvPr id="3" name="Chart 2"/><c:chart r:id="rId2"/></graphicFrame></wsDr>"#
    );
    let series = |name: &str, cells: &str| {
        format!(
            r#"<c:ser><c:tx>{name}</c:tx><c:cat><c:strRef><c:f>Sales!$A$1:$A$3</c:f></c:strRef></c:cat><c:val><c:numRef><c:f>{cells}</c:f><c:numCache><c:pt><c:v>7</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser>"#
        )
    };
    let axis = "<c:valAx><c:title><a:t>Euros</a:t></c:title></c:valAx>";
    let first = format!(
        r#"<c:chartSpace {ns}><c:chart><c:title><a:t>Tea &amp; </a:t><a:t>cake</a:t></c:title><c:plotArea><c:lineChart>{}</c:lineChart><c:barChart>{}</c:barChart>{axis}</c:plotArea></c:chart></c:chartSpace>"#,
        series("<c:v>Say \"hi\"</c:v>", "Sales!$C$1:$C$3"),
        series("<c:strRef><c:f>'My cells'!$B$1</c:f></c:strRef>", "'My cells'!$B$2:$B$4"),
    );
    let second = format!(
        r#"<c:chartSpace {ns}><c:chart><c:plotArea><c:pieChart>{}</c:pieChart>{axis}</c:plotArea></c:chart></c:chartSpace>"#,
        series("", "Sales!$C$1")
    );
    let parts = [
        ("xl/worksheets/_rels/sheet1.xml.rels", &*relations(&[("drawing", "../drawing.xml")])),
        ("xl/drawing.xml", &*drawing),
        ("xl/_rels/drawing.xml.rels", &*relations(&[("chart", "one.xml"), ("chart", "two.xml")])),
        ("xl/one.xml", &*first),
        ("xl/two.xml", &*second),
    ];
    let opened = open(&file("", &parts)).unwrap();
    let words = opened.sheets[0].charts.iter().flat_map(|chart| {
        let series = chart.series.iter();
        series.map(|it| format!("{} {} {} {}", chart.name, it.has_bars, it.name, it.values))
    });
    let expected = [
        "Tea & cake true 'My cells'!$B$1 'My cells'!$B$2:$B$4",
        "Tea & cake false \"Say \"\"hi\"\"\" Sales!$C$1:$C$3",
        "Chart 2 true  Sales!$C$1",
    ];
    assert_eq!(words.collect::<Vec<_>>(), expected);
    assert_eq!(opened.sheets[0].charts[0].series[0].labels, "Sales!$A$1:$A$3");
}

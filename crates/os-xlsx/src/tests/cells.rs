//! Values, formats, merged cells and sheets.

use super::*;
use crate::Whole;

const ROW: &str =
    r#"<row r="1" ht="30" x="keep"><c r="A1" s="1" t="s"><v>4</v></c><c r="C1"><v>1</v></c></row>"#;

#[test]
fn leaves_everything_else_byte_by_byte() {
    let odd = "<?xml version='1.0'?>\r\n<a  b = 'c'>\u{feff}<!-- d --></a >";
    let behind = "<extLst><ext uri='{1}'><new:thing  xmlns:new='n' a=\"1\"/></ext></extLst>";
    let old = file("", &[("xl/worksheets/sheet1.xml", &sheet(ROW, behind)), ("odd/part.xml", odd)]);
    let new = saved(&old, &[set("B2", Content::Number(1.5))]).bytes;
    let names = Package::open(&old).unwrap().names();
    assert_eq!(names, Package::open(&new).unwrap().names());
    for name in names.iter().filter(|name| !name.ends_with("sheet1.xml")) {
        assert_eq!(part(&old, name), part(&new, name), "{name}");
    }
    let wanted = format!(r#"{ROW}<row r="2"><c r="B2"><v>1.5</v></c></row>"#);
    assert_eq!(first_sheet(&new), sheet(&wanted, behind));
}

#[test]
fn writes_every_kind_of_content() {
    let old = file(ROW, &[]);
    let all = [
        ("A1", Content::Text(" a<b\n_x0041_\u{7}".into())),
        ("B1", Content::Bool(true)),
        ("C1", Content::Empty),
        ("D1", Content::Error("#N/A".into())),
        ("E1", Content::Number(1e-300)),
        ("F1", Content::Number(0.1)),
        ("G1", Content::Formula("A1&\"<\"".into())),
    ];
    let steps: Vec<Step> = all.map(|(at, content)| set(at, content)).into();
    let xml = changed(&old, &steps);
    has(&xml, r#"<row r="1" ht="30" x="keep"><c r="A1" s="1" t="inlineStr"><is>"#);
    has(&xml, "<t xml:space=\"preserve\"> a&lt;b\n_x005F_x0041__x0007_</t>");
    has(&xml, r#"<c r="B1" t="b"><v>1</v></c><c r="C1"/>"#);
    has(&xml, r##"<c r="D1" t="e"><v>#N/A</v></c><c r="E1"><v>1E-300</v></c>"##);
    has(&xml, r#"<c r="F1"><v>0.1</v></c><c r="G1"><f>A1&amp;"&lt;"</f></c></row>"#);
    let endless = refused(&old, set("A1", Content::Number(f64::NAN)));
    assert!(matches!(endless, Refused::Content(_)));
}

#[test]
fn a_number_format_keeps_the_rest_of_the_style() {
    let old = file(ROW, &[]);
    let format = |at: &str, code: &str| Step::Format {
        sheet: "sales".into(),
        area: area(at),
        code: code.into(),
    };
    let new = save(&old, &[format("A1:B1", "0.00%"), format("C1", "0 \"kg\"")], Calculator::Excel);
    let new = new.unwrap().bytes;
    has(&first_sheet(&new), r#"<c r="A1" s="2" t="s"><v>4</v></c>"#);
    let styles = part(&new, "xl/styles.xml");
    has(&styles, r#"numFmtId="10""#);
    has(&styles, r#"formatCode="0 &quot;kg&quot;""#);
}

#[test]
fn merging_keeps_only_the_first_content() {
    let old = file(ROW, &[]);
    let merge = Step::Merge { sheet: "Sales".into(), area: area("A1:C2") };
    let xml = changed(&old, std::slice::from_ref(&merge));
    has(&xml, r#"<c r="A1" s="1" t="s"><v>4</v></c><c r="C1"/>"#);
    has(&xml, r#"</sheetData><mergeCells count="1"><mergeCell ref="A1:C2"/></mergeCells>"#);
    let new = save(&old, &[merge], Calculator::Excel).unwrap().bytes;
    assert_eq!(refused(&new, set("B1", Content::Bool(true))), Refused::Cuts(Whole::Merged));
    let unmerge = Step::Unmerge { sheet: "Sales".into(), area: area("A1:C2") };
    assert!(!changed(&new, &[unmerge]).contains("mergeCell"));
}

#[test]
fn a_new_sheet_can_be_used_at_once() {
    let old = file(ROW, &[]);
    let at = Place::new(0, 0);
    let steps = [
        Step::AddSheet { name: "Q1 & Q2".into() },
        Step::Set { sheet: "Q1 & Q2".into(), at, content: Content::Formula("Sales!C1+1".into()) },
    ];
    let new = saved(&old, &steps);
    assert_eq!((new.results, new.left_to_excel), (1, 0));
    has(
        &part(&new.bytes, "xl/workbook.xml"),
        r#"<sheet name="Q1 &amp; Q2" sheetId="3" r:id="rId4"/>"#,
    );
    has(&part(&new.bytes, "xl/worksheets/sheet3.xml"), "<f>Sales!C1+1</f><v>2</v>");
    for name in ["sales", "", "a/b", "'x'", &"x".repeat(32)] {
        let add = Step::AddSheet { name: name.into() };
        assert_eq!(refused(&old, add), Refused::SheetName(name.into()));
    }
}

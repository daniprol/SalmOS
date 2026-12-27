//! The saved results of formulas: new where IronCalc is right, gone where it can't tell, the old ones elsewhere.

use super::*;

/// B1 is right, C1 uses it, D1 has another result than IronCalc finds, and E1 uses that.
const CELLS: &str = r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1+1</f><v>2</v></c><c r="C1"><f>B1*10</f><v>20</v></c><c r="D1"><f>A1+5</f><v>77</v></c><c r="E1"><f>D1</f><v>77</v></c><c r="F1"><f>Z1</f><v>3</v></c></row>"#;

#[test]
fn a_change_reaches_everything_that_depends_on_it() {
    let new = saved(&file(CELLS, &[]), &[set("A1", Content::Number(4.0))]);
    assert_eq!((new.results, new.left_to_excel), (2, 2));
    let xml = first_sheet(&new.bytes);
    has(&xml, r#"<c r="B1"><f>A1+1</f><v>5</v></c><c r="C1"><f>B1*10</f><v>50</v></c>"#);
    // Nothing wrong stays, and nobody else's result is touched.
    has(&xml, r#"<c r="D1"><f>A1+5</f></c><c r="E1"><f>D1</f></c><c r="F1"><f>Z1</f><v>3</v></c>"#);
    has(&part(&new.bytes, "xl/workbook.xml"), r#"<calcPr fullCalcOnLoad="1"/>"#);
}

#[test]
fn without_ironcalc_excel_does_it_all() {
    let steps = [set("A1", Content::Number(4.0))];
    let new = save(&file(CELLS, &[]), &steps, Calculator::Excel).unwrap();
    assert_eq!((new.results, new.left_to_excel), (0, 4));
    has(&first_sheet(&new.bytes), r#"<c r="F1"><f>Z1</f><v>3</v></c>"#);
}

#[test]
fn a_new_formula_has_its_result() {
    let steps = [formula("A2", "IFS(A1=1,\"one\")"), formula("B2", "NoSuchName")];
    let new = saved(&file(CELLS, &[]), &steps);
    let xml = first_sheet(&new.bytes);
    has(&xml, r#"<c r="A2" t="str"><f>_xlfn.IFS(A1=1,"one")</f><v>one</v></c>"#);
    has(&xml, r#"<c r="B2"><f>NoSuchName</f></c>"#);
}

#[test]
fn a_file_without_formulas_stays_without() {
    let old = file(r#"<row r="1"><c r="A1"><v>1</v></c></row>"#, &[]);
    let new = saved(&old, &[set("A1", Content::Number(4.0))]);
    assert_eq!(part(&old, "xl/workbook.xml"), part(&new.bytes, "xl/workbook.xml"));
}

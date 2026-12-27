//! Finding references in formulas, and checking those that a person typed.

use crate::formula::{Found, found_in, translate};
use crate::place::Place;
use crate::typed::for_file;

/// What the formula names, in short.
fn names(formula: &str) -> Vec<String> {
    let name = |found| match found {
        Found::Reference(reference) => reference.write(),
        Found::ManySheets => "many sheets".into(),
        Found::Name(sheet, name) => sheet.map(|sheet| sheet + "!").unwrap_or_default() + &name,
        Found::Function(name) => name + "()",
    };
    found_in(formula).into_iter().map(name).collect()
}

#[test]
fn finds_only_what_is_a_reference() {
    assert_eq!(names("SUM(A1:$B$2,c:c,4:5)"), ["SUM()", "A1:$B$2", "C:C", "4:5"]);
    assert_eq!(names("\"A1\"&\"a\"\"B2\"&LOG10(B1)"), ["LOG10()", "B1"]);
    assert_eq!(names("'It''s'!A1+Total+S!Local"), ["'It''s'!A1", "Total", "S!Local"]);
    assert_eq!(names("SUM(Jan:Dec!B2)+Sales[Q1]"), ["SUM()", "many sheets", "Sales[Q1]"]);
    // In another file, an error, numbers, and columns that no sheet has.
    assert!(names("[1]S!A1+'[b.xlsx]S'!A1+#REF!+1E5+TRUE").is_empty());
    assert_eq!(names("ABCD1+XFE1"), ["ABCD1", "XFE1"]);
}

#[test]
fn a_shared_formula_goes_on_from_its_cell() {
    let [from, to] = [Place::new(1, 1), Place::new(3, 2)];
    assert_eq!(translate("A1+$A$1+A$1*S!B:B", from, to), "B3+$A$1+B$1*S!C:C");
}

#[test]
fn typed_formulas_get_the_names_that_files_have() {
    let good = [
        ("sum(a1:b2)", "SUM(A1:B2)"),
        ("ifs(A1>=1,\"xlookup(\",true,-B1%)", "_xlfn.IFS(A1>=1,\"xlookup(\",true,-B1%)"),
        ("_xlfn.XLOOKUP(1,A:A,B:B)", "_xlfn.XLOOKUP(1,A:A,B:B)"),
        ("SUM((A1,B2 B1:C3),,)", "SUM((A1,B2 B1:C3),,)"),
        ("NOW()", "NOW()"),
        ("SUM({1,-2;3,TRUE})", "SUM({1,-2;3,TRUE})"),
        ("A1:INDEX(B:B,3)", "A1:INDEX(B:B,3)"),
        (" Año * 'a b'!$A$1 <> #N/A", " Año * 'a b'!$A$1 <> #N/A"),
        ("[1]S!A1+SUM(Sales[Amount])", "[1]S!A1+SUM(Sales[Amount])"),
    ];
    for (typed, wanted) in good {
        assert_eq!(for_file(typed).as_deref(), Ok(wanted), "{typed}");
    }
}

#[test]
fn a_formula_that_excel_could_not_read_is_refused() {
    let bad = [
        "",
        "=A1",
        "SUM(",
        "SUM(A1",
        "A1)",
        "1 2",
        "1+",
        "*2",
        "A1 +",
        "\"a",
        "'a b!A1",
        "5A",
        "1.5.2",
        "{1,A1}",
        "{1,2",
        "SUM(A1;B1)",
        "A1#",
        "@A1",
        "Sales[@Amount]",
        "A1:",
        "1:",
        "S!",
        "()",
        "A1 \"x\"",
        "FILTER(A:A,B:B)",
        "LET(x,1,x)",
    ];
    for typed in bad {
        assert!(for_file(typed).is_err(), "{typed}");
    }
    let deep = |count| "(".repeat(count) + "1" + &")".repeat(count);
    assert!(for_file(&deep(60)).is_ok());
    assert!(for_file(&deep(4_000)).is_err());
    assert!(for_file(&("-".repeat(8_000) + "1")).is_err());
    assert!(for_file(&("1".to_string() + &"+1".repeat(5_000))).is_err());
}

//! CSV files with formulas, without the program around it.

use os_core::document::lines_of;
use os_core::document::results::ShownKind;

use super::cells::calculate;

/// What the cells show that have a result, row by row.
fn shown(text: &str) -> String {
    let results = calculate(&lines_of(text), "UTC").unwrap();
    let cell = |cell: &os_core::document::results::ShownCell| {
        let sign = if cell.kind == ShownKind::Error { "!" } else { "" };
        format!("{}:{}{sign}", cell.column, cell.text)
    };
    let rows = results.iter().map(|row| row.iter().map(cell).collect::<Vec<_>>().join(" "));
    rows.collect::<Vec<_>>().join("|")
}

#[test]
fn formulas_count_rows_and_not_lines() {
    assert_eq!(shown("a,\"two\nlines\"\n1,2\n\"=SUM(A2,B2)\",=A9/0\n"), "|||0:3 1:#DIV/0!!|");
}

#[test]
fn numbers_are_written_as_in_the_file() {
    assert_eq!(shown("name;price;double\na;1,5;=B2*2\nb;2,50 €;=B3+B2"), "|2:3|2:4.00 €");
    assert_eq!(shown("1;2\n3;=A1/4"), "|1:0,25");
}

#[test]
fn a_formula_can_fill_other_cells() {
    assert_eq!(shown("3,=SORT(A1:A3)\n1,\n2,"), "1:1|1:2|1:3");
    assert_eq!(shown("2024-01-31,=A1+1"), "1:2024-02-01");
}

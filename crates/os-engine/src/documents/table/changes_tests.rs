//! What each change does to the lines of a file.

use os_core::document::results::{ShownCell, ShownKind};
use os_core::document::{lines_of, text_of};
use serde_json::{Value, json};

use super::changes::steps_for;

/// The text after some changes. All of their steps can also be taken back.
fn changed(text: &str, changes: Value) -> String {
    let separator = if text.contains(';') { ';' } else { ',' };
    let changes: Vec<_> = serde_json::from_value(json!([changes])).unwrap();
    let mut lines = lines_of(text);
    let steps = match steps_for(&lines, separator, &Vec::new(), &changes) {
        Ok(steps) => steps,
        Err(error) => return error.to_string(),
    };
    steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
    let new = text_of(&lines);
    steps.iter().rev().for_each(|step| step.turned().apply(&mut lines).unwrap());
    assert_eq!(text_of(&lines), text);
    new
}

#[test]
fn formulas_follow_the_rows_and_columns_they_are_about() {
    let text = "a,b\n1,=A2*2\n3,\"=SUM(A2:A3,B2)\"\n";
    let insert = |at: &str| changed(text, json!({ "change": "insert", "at": at }));
    assert_eq!(insert("2"), "a,b\n,\n1,=A3*2\n3,\"=SUM(A3:A4,B3)\"\n");
    assert_eq!(insert("3:4"), "a,b\n1,=A2*2\n,\n,\n3,\"=SUM(A2:A5,B2)\"\n");
    assert_eq!(insert("A"), ",a,b\n,1,=B2*2\n,3,\"=SUM(B2:B3,C2)\"\n");
    let remove = |at: &str| changed(text, json!({ "change": "remove", "at": at }));
    assert_eq!(remove("2:2"), "a,b\n3,\"=SUM(A2:A2,#REF!)\"\n");
    assert_eq!(remove("A"), "b\n=#REF!*2\n\"=SUM(#REF!,A2)\"\n");
    assert_eq!(remove("1:9"), "", "a file always has a line");
}

#[test]
fn a_row_can_have_several_lines() {
    let text = "a,\"two\nlines\"\nb,=A1\nc,=A2";
    let insert = changed(text, json!({ "change": "insert", "at": "2" }));
    assert_eq!(insert, "a,\"two\nlines\"\n,\nb,=A1\nc,=A3");
    let put = changed(text, json!({ "change": "put", "at": "B2", "text": "x" }));
    assert_eq!(put, "a,\"two\nlines\"\nb,x\nc,=A2");
}

#[test]
fn cells_are_written_wherever_somebody_names_them() {
    let put = |at: &str, text: &str| {
        changed("a,b\n1,2\n", json!({ "change": "put", "at": at, "text": text }))
    };
    assert_eq!(put("b2", "=SUM(A1,A2)"), "a,b\n1,\"=SUM(A1,A2)\"\n");
    assert_eq!(put("A2:B2", "x"), "a,b\nx,x\n");
    assert_eq!(put("B2", "3\t4\n5"), "a,b\n1,3,4\n,5\n");
    assert_eq!(put("A5", "far"), "a,b\n1,2\n\n\nfar\n");
    assert!(put("A900000", "x").contains("too far away"));
    assert!(put("total", "x").contains("“total”"));
}

#[test]
fn cells_go_on_in_others() {
    let fill = |text: &str, from: &str, at: &str| {
        changed(text, json!({ "change": "fill", "from": from, "at": at }))
    };
    assert_eq!(fill("1\n2", "A1:A2", "A1:A5"), "1\n2\n3\n4\n5");
    assert_eq!(fill("0.1\n0.2", "A1:A2", "A1:A4"), "0.1\n0.2\n0.3\n0.4");
    assert_eq!(fill("7", "A1", "A1:A3"), "7\n7\n7");
    assert_eq!(fill("2024-02-28", "A1", "A1:A3"), "2024-02-28\n2024-02-29\n2024-03-01");
    assert_eq!(fill("1,=A1+$A$1\n2\n3", "B1", "B2:B3"), "1,=A1+$A$1\n2,=A2+$A$1\n3,=A3+$A$1");
    assert_eq!(fill("1,3", "A1:B1", "A1:D1"), "1,3,5,7");
    assert_eq!(fill("a;1,5\nb;2,5\n;", "B1:B2", "B3"), "a;1,5\nb;2,5\n;3,5");
    assert_eq!(fill("a\nb\n\n\n", "A1:A2", "A3:A5"), "a\nb\na\nb\na");
    assert_eq!(fill("$5\n$6\n", "A1:A2", "A3"), "$5\n$6\n$5");
}

#[test]
fn rows_are_sorted_with_their_formulas() {
    let text = "name,amount,double\nzoe,10,=B2*2\nana,9,=B3*2\nbob,,\n";
    let sort =
        |by: &str, down: bool| changed(text, json!({ "change": "sort", "by": by, "down": down }));
    assert_eq!(sort("B", false), "name,amount,double\nana,9,=B2*2\nzoe,10,=B3*2\nbob,,\n");
    assert_eq!(sort("A", true), "name,amount,double\nzoe,10,=B2*2\nbob,,\nana,9,=B4*2\n");
    let with_sum = "n\n2\n1\n\n9\n8";
    let sort = |by: &str| changed(with_sum, json!({ "change": "sort", "by": by }));
    assert_eq!([sort("A"), sort("A5")], ["n\n1\n2\n\n9\n8", "n\n2\n1\n\n8\n9"]);
    let part = json!({ "change": "sort", "by": "A", "at": "A1:A3" });
    assert_eq!(changed("b,1\na,2\nc,3", part), "a,1\nb,2\nc,3");
    assert_eq!(changed("b\na\n", json!({ "change": "sort", "by": "A" })), "a\nb\n");
}

#[test]
fn a_formula_is_sorted_by_its_result() {
    let lines = lines_of("n,x\na,=1+9\nb,=1+1");
    let shown = |text: &str| {
        vec![ShownCell {
            column: 1,
            text: text.into(),
            kind: ShownKind::Number,
            exact: String::new(),
        }]
    };
    let results = vec![Vec::new(), shown("10"), shown("2")];
    let sort = vec![serde_json::from_value(json!({ "change": "sort", "by": "B" })).unwrap()];
    let mut sorted = lines.clone();
    for step in steps_for(&lines, ',', &results, &sort).unwrap() {
        step.apply(&mut sorted).unwrap();
    }
    assert_eq!(text_of(&sorted), "n,x\nb,=1+1\na,=1+9");
}

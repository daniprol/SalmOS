use os_core::document::{lines_of, text_of};
use os_core::{Line, LineKind};

use super::*;

const BANK: &str = "Date,Text,Amount,Group\n02/12,REPSOL 3312,-61.20,Vehicle\n02/12,SALTOKI,-318.44,Stock\n\
    03/12,BAR PEPE,-14.50,Food\n03/12,CEPSA,-55.00,\n04/12,REXEL,-129.90,\n05/12,MAKRO 12,-87.15,\n";

fn fill(at: &str, from: Option<&str>) -> Fill {
    let from = from.map(String::from);
    Fill { id: "table".into(), path: "a.csv".into(), at: at.into(), from }
}

fn row(row: usize, text: &[&str]) -> FilledRow {
    let text = text.iter().map(|text| text.to_string()).collect();
    FilledRow { row, text, unsure: String::new() }
}

fn csv(text: &str) -> Document {
    Document::new("a.csv", text, None)
}

/// The rows of a model, and the columns, counted as people do.
fn asked(text: &str, fill: &Fill) -> (Vec<usize>, Vec<usize>, String) {
    let it = csv(text).to_fill(fill).unwrap();
    let count = |rows: &[usize]| rows.iter().map(|row| row + 1).collect::<Vec<_>>();
    (count(&it.examples), count(&it.rest), it.columns.iter().map(|it| column_name(*it)).collect())
}

fn filled(text: &str, fill: &Fill, cells: &[FilledRow]) -> String {
    let steps = csv(text).steps_to_fill(fill, cells).unwrap();
    let mut lines = lines_of(text);
    steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
    text_of(&lines)
}

#[test]
fn different_words_are_for_a_model_and_the_same_ones_are_copied() {
    let all = fill("D2:D7", Some("D2:D4"));
    assert_eq!(asked(BANK, &all), (vec![2, 3, 4], vec![5, 6, 7], "D".into()));
    for (at, from) in [("D2:D7", "D4"), ("C2:C7", "C2:C4"), ("A2:A7", "A2:A3")] {
        assert_eq!(asked(BANK, &fill(at, Some(from))).2, "", "{from} counts on or is one word");
    }
    // To the side, and where no other cell says anything, there is nothing to find out.
    assert_eq!(asked(BANK, &fill("B2:E4", Some("B2:B4"))).2, "");
    assert_eq!(asked("Mon\nTue\n\n", &fill("A1:A3", Some("A1:A2"))).2, "");
}

#[test]
fn an_empty_column_is_filled_as_far_as_the_table_goes() {
    for at in ["D5", "D2", "D4:D7", "D:D"] {
        assert_eq!(
            asked(BANK, &fill(at, None)),
            (vec![2, 3, 4], vec![5, 6, 7], "D".into()),
            "{at}"
        );
    }
    assert_eq!(asked(BANK, &fill("D5:D6", None)).1, [5, 6], "only what is selected");
    let sums = format!("{BANK},,,\n,Sum,=SUM(C2:C7),\n");
    assert_eq!(asked(&sums, &fill("D5", None)).1, [5, 6, 7], "what is below an empty row stays");
    let error = |at| csv(BANK).to_fill(&fill(at, None)).unwrap_err().to_string();
    assert!(error("E3").contains("by hand"), "{}", error("E3"));
    assert!(error("B3").contains("no empty cell"), "{}", error("B3"));
    // The name of a column says something too.
    assert_eq!(asked("City,Country\nParis,\nRome,\n", &fill("B2", None)).1, [2, 3]);
}

#[test]
fn formulas_and_lists_of_numbers_need_no_model() {
    let table = "a,b\n1,=A2*2\n2,\n3,=A4*2\n4,\n";
    assert_eq!(filled(table, &fill("B3", None), &[]), "a,b\n1,=A2*2\n2,=A3*2\n3,=A4*2\n4,=A5*2\n");
    let table = "n,what\n1,a\n2,b\n3,c\n,d\n,e\n";
    assert_eq!(filled(table, &fill("A5", None), &[]), "n,what\n1,a\n2,b\n3,c\n4,d\n5,e\n");
    // Two numbers can be anything, such as the tax of the amounts beside them.
    let table = "net,tax\n100,21\n200,42\n50,\n";
    assert_eq!(asked(table, &fill("B4", None)).2, "B");
}

#[test]
fn an_answer_fills_only_what_was_asked() {
    let all = fill("D2:D7", Some("D2:D4"));
    let answer = [row(5, &["Vehicle"]), row(6, &["Stock, small\nparts"]), row(7, &[""])];
    let done = filled(BANK, &all, &answer);
    let rest: Vec<&str> = done.lines().skip(4).collect();
    assert_eq!(
        rest,
        [
            "03/12,CEPSA,-55.00,Vehicle",
            "04/12,REXEL,-129.90,\"Stock, small parts\"",
            "05/12,MAKRO 12,-87.15,"
        ]
    );
    assert_eq!(done.lines().nth(1), BANK.lines().nth(1), "the examples stay");

    // Ctrl+E never writes over something.
    let table = "a,b,c\nx,1,p\ny,2,q\nz,,mine\nw,,\n";
    let done = filled(table, &fill("B4:C5", None), &[row(4, &["3", "no"]), row(5, &["4", "r"])]);
    assert_eq!(done, "a,b,c\nx,1,p\ny,2,q\nz,3,mine\nw,4,r\n");
    assert!(csv(BANK).steps_to_fill(&all, &[row(5, &["a", "b"])]).is_err());
}

#[test]
fn dragging_fills_formulas_beside_words_too() {
    let table = "x,1,Food,=B1*2\ny,2,Stock,=B2*2\nz,3,,\nw,4,old,\n";
    let all = fill("C1:D4", Some("C1:D2"));
    assert_eq!(asked(table, &all).2, "C");
    let done = filled(table, &all, &[row(3, &["Food"])]);
    // Nobody said anything about the last row.
    assert_eq!(done, "x,1,Food,=B1*2\ny,2,Stock,=B2*2\nz,3,Food,=B3*2\nw,4,old,=B4*2\n");
}

#[test]
fn a_model_sees_rows_with_their_numbers_and_not_what_goes_away() {
    let document = csv(&BANK.replace("CEPSA,-55.00,", "CEPSA,-55.00,old"));
    let all = fill("D2:D7", Some("D2:D4"));
    let (state, asked) = document.rows_to_fill(&all, &document.to_fill(&all).unwrap()).unwrap();
    assert_eq!(state["examples"][0], json!([2, ["02/12", "REPSOL 3312", "-61.20", "Vehicle"]]));
    assert_eq!(state["rest"][0], json!([5, ["03/12", "CEPSA", "-55.00", ""]]));
    assert_eq!(state["first_row"][3], "Group");
    assert_eq!((&state["columns"], &state["all_columns"][3]), (&json!(["D"]), &json!("D")));
    assert_eq!((asked[0].row, asked[0].words[3].as_str()), (4, "old"));
    assert!(document.is_as_before(&all, &asked[0]) && !csv(BANK).is_as_before(&all, &asked[0]));
}

#[test]
fn a_long_table_is_filled_in_parts() {
    let rows =
        |row: usize| format!("{row}x,{}", if row < 150 { ["a", "b", "c"][row % 3] } else { "" });
    let table = (0..1000).map(rows).collect::<Vec<_>>().join("\n");
    let it = csv(&table).to_fill(&fill("B1:B1000", None)).unwrap();
    assert_eq!((it.examples.len(), it.rest.len(), it.left), (MOST_EXAMPLES, MOST_ROWS, 450));
}

#[test]
fn a_sheet_of_a_book_is_filled_in_its_own_rows() {
    let line = |kind, text: &str| Line { kind, ..Line::from(&*text.replace('|', "\u{1f}")) };
    let row_of = |text| line(LineKind::Row, text);
    let mut lines =
        vec![line(LineKind::Sheet, "One"), row_of("a|b"), line(LineKind::Sheet, "It's")];
    lines.extend(["name|kind", "tea|drink", "cake|food", "milk"].map(row_of));
    let mut document = csv("");
    document.replace_lines(lines.clone());
    let at = fill(&named("It's", "B4"), None);
    assert_eq!(at.at, "'It''s'!B4");
    let way = document.to_fill(&at).unwrap();
    assert_eq!((way.examples, way.rest), (vec![1, 2], vec![3]));
    let steps = document.steps_to_fill(&at, &[row(4, &["drink"])]).unwrap();
    steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
    assert_eq!(lines[6].text, "milk\u{1f}drink");
}

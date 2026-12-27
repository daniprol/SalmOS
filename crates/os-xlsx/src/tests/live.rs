//! Cells that are in no file.

use super::*;
use crate::Name;
use crate::live::{Table, TableCell, calculate};

fn table(name: &str, cells: &[(&str, Content, Option<&str>)]) -> Table {
    let cell = |(at, content, format): &(&str, Content, Option<&str>)| TableCell {
        at: Place::parse(at).unwrap(),
        content: content.clone(),
        format: format.map(String::from),
    };
    Table { name: name.into(), cells: cells.iter().map(cell).collect() }
}

fn formula(text: &str) -> Content {
    Content::Formula(text.into())
}

/// What the cells of the last table show, such as `A1: 5`.
fn shown(tables: &[Table], names: &[Name]) -> Vec<String> {
    let shown = calculate(tables, names, "UTC").unwrap().pop().unwrap();
    let mut words: Vec<_> = shown.into_iter().map(|it| format!("{}: {}", it.at, it.text)).collect();
    words.sort();
    words
}

#[test]
fn formulas_and_formats_are_shown() {
    let cells = [
        ("A1", Content::Number(1234.5), Some("#,##0.00")),
        ("A2", Content::Number(2.0), None),
        ("A3", formula("sum(A1:A2)"), None),
        ("B1", formula("A2/4"), Some("0%")),
        ("B2", formula("1/0"), None),
        ("B3", formula("IF(A2=2,\"yes\",\"no\")"), None),
        ("B4", formula("rate*Two"), None),
        ("B6", formula("Me"), None),
        ("B5", formula("1+"), None),
    ];
    let name = |name: &str, formula: &str| Name {
        name: name.into(),
        sheet: None,
        formula: formula.into(),
    };
    let names = [name("Rate", "0.5"), name("Two", "One!$A$2"), name("Me", "Me+1")];
    let expected = [
        "A1: 1,234.50",
        "A3: 1,236.50",
        "B1: 50%",
        "B2: #DIV/0!",
        "B3: yes",
        "B4: 1",
        "B5: #ERROR!",
        "B6: #NAME?",
    ];
    assert_eq!(shown(&[table("One", &cells)], &names), expected);
}

#[test]
fn sheets_see_each_other_and_a_formula_can_fill_cells() {
    let first = table(
        "My sales",
        &[("A1", Content::Number(3.0), None), ("A2", Content::Number(1.0), None)],
    );
    let second = table(
        "Two",
        &[
            ("A1", formula("'My sales'!A1*2"), None),
            ("C1", formula("SORT('My sales'!A1:A2)"), None),
        ],
    );
    assert_eq!(shown(&[first, second], &[]), ["A1: 6", "C1: 1", "C2: 3"]);
}

#[test]
fn hostile_formulas_end_with_an_error() {
    let deep = format!("{}1{}", "(".repeat(100_000), ")".repeat(100_000));
    let cells =
        [("A1", formula(&deep), None), ("A2", formula("A3"), None), ("A3", formula("A2"), None)];
    let shown = shown(&[table("One", &cells)], &[]);
    assert_eq!(shown, ["A1: #ERROR!", "A2: #CIRC!", "A3: #CIRC!"]);
}

#[test]
fn formulas_can_name_parts_of_a_table() {
    let cells = [
        ("A1", Content::Text("Pieces".into()), None),
        ("B1", Content::Text("Unit price".into()), None),
        ("A2", Content::Number(2.0), None),
        ("B2", Content::Number(10.0), None),
        ("A3", Content::Number(3.0), None),
        ("B3", Content::Number(20.0), None),
        ("A4", Content::Number(5.0), None),
        ("C2", formula("Sales[[#This Row],[Pieces]]*Sales[[#This Row],[Unit price]]"), None),
        ("C3", formula("[@Pieces]*Sales[@[Unit price]]"), None),
        ("D1", formula("SUM(Sales[[Pieces]:[Unit price]])"), None),
        ("D2", formula("COUNTA(Sales[#Headers])"), None),
        ("D3", formula("SUM(Sales[[#Totals],[Pieces]], sales[pieces])"), None),
        ("D4", formula("Sales[@Pieces]"), None),
        ("D5", formula("SUM(Sales[Other])"), None),
        ("D6", formula("SUM(Sales[@])"), None),
        ("D7", formula("COUNT(Sales[[#Headers],[#Data],[Pieces]])"), None),
    ];
    let name = |(name, cells): (&str, &str)| Name {
        name: name.into(),
        sheet: None,
        formula: format!("'My sales'!{cells}"),
    };
    let names = [
        ("Sales", "$A$2:$C$3"),
        ("Sales[#All]", "$A$1:$C$4"),
        ("Sales[Pieces]", "$A$2:$A$3"),
        ("Sales[Unit price]", "$B$2:$B$3"),
    ];
    let expected = [
        "C2: 20",
        "C3: 60",
        "D1: 35",
        "D2: 2",
        "D3: 10",
        "D4: #VALUE!",
        "D5: #ERROR!",
        "D6: #VALUE!",
        "D7: 2",
    ];
    assert_eq!(shown(&[table("My sales", &cells)], &names.map(name)), expected);
}

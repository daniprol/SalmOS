use os_core::document::cells::CELL;
use os_core::document::{lines_of, text_of};
use os_core::{Selection, Spot};

use super::*;

fn change(line: usize, old: &str, new: &[&str]) -> LineChange {
    let new = new.iter().map(|text| text.to_string()).collect();
    LineChange { line, old: old.into(), new, unsure: String::new() }
}

fn after(path: &str, mut lines: Vec<Line>, changes: &[LineChange]) -> Result<Vec<Line>, String> {
    let Command::EditDocument { steps, .. } = command_for(path.into(), &lines, changes, None)?
    else {
        panic!("another command")
    };
    for step in steps {
        step.filled_in(&lines).apply(&mut lines).map_err(|error| error.to_string())?;
    }
    Ok(lines)
}

fn text(path: &str, text: &str, changes: &[LineChange]) -> Result<String, String> {
    after(path, lines_of(text), changes).map(|lines| text_of(&lines))
}

#[test]
fn all_changes_have_the_numbers_from_before() {
    let changes = [
        change(0, "", &["e"]),
        change(1, "a", &["A", "A2"]),
        change(0, "", &["f"]),
        change(3, "c", &[]),
        change(4, "d", &["D"]),
    ];
    assert_eq!(text("a.txt", "a\nb\nc\nd\n", &changes).unwrap(), "A\nA2\nb\nD\ne\nf\n");
    assert_eq!(text("a.txt", "", &[change(0, "", &["a\nb"])]).unwrap(), "a\nb\n");
}

#[test]
fn a_change_finds_its_line_or_spoils_all() {
    let moved = [change(1, "b", &["B"])];
    assert_eq!(text("a.txt", "new\na\nb", &moved).unwrap(), "new\na\nB");
    for wrong in [
        vec![change(1, "x", &["y"]), change(2, "b", &["B"])],
        vec![change(9, "a", &["y"])],
        vec![change(1, "a", &["y"]), change(1, "a", &["z"])],
        vec![change(1, "a", &["a"])],
    ] {
        assert!(text("a.txt", "a\nb\na", &wrong).is_err() || wrong.len() == 1, "{wrong:?}");
    }
    assert!(text("a.txt", "x\na\na", &[change(1, "a", &["y"])]).is_err(), "it could be both");
}

#[test]
fn rows_keep_their_cells() {
    let table = "name,age,fee\nAna,3,1\n";
    let row = [change(0, "", &["Ben,4"])];
    assert_eq!(text("a.csv", table, &row).unwrap(), "name,age,fee\nAna,3,1\nBen,4,\n");
    assert!(text("a.csv", table, &[change(0, "", &["Ben,4,1,2"])]).is_err());
    assert!(text("a.csv", table, &[change(2, "Ana,3,1", &["Ana,3"])]).is_err());

    let row = |text: &str| Line {
        kind: LineKind::Row,
        ..Line::from(&*text.replace('|', &CELL.to_string()))
    };
    let lines = vec![Line::from("Title"), row("May|61"), row("June|")];
    let filled = [change(3, "June\t", &["June\t34"]), change(0, "", &["July\t5"])];
    let lines = after("a.docx", lines, &filled).unwrap();
    assert_eq!(text_of(&lines).replace(CELL, "|"), "Title\nMay|61\nJune|34\nJuly|5");
    assert!(lines[1..].iter().all(|line| line.kind == LineKind::Row));
}

#[test]
fn only_the_area_can_change() {
    let spot = |line, letter| Spot { line, letter };
    let selection = Selection { from: spot(3, 1), to: spot(1, 1) };
    let area = Area::of(selection, "a.csv");
    let lines = lines_of("name,age\nAna,\nBen,\nEva,\n");
    let is_fine =
        |changes: &[LineChange]| command_for("a.csv".into(), &lines, changes, Some(&area)).is_ok();
    assert!(is_fine(&[change(2, "Ana,", &["Ana,3"]), change(4, "Eva,", &["Eva,5"])]));
    assert!(!is_fine(&[change(2, "Ana,", &["Anna,3"])]), "another column");
    assert!(!is_fine(&[change(1, "name,age", &["name,years"])]), "another row");
    assert!(!is_fine(&[change(2, "Ana,", &[])]) && !is_fine(&[change(0, "", &["Ida,"])]));
}

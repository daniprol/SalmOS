//! Comparisons: which lines are beside each other, and the question that shows them.

use os_core::{DiffKind, DiffLine};

use super::*;
use crate::ui::layout::diff::{DiffCell, DiffPart, RowContent};

fn line(kind: DiffKind, number: u32, text: &str) -> DiffLine {
    DiffLine { kind, text: text.into(), number: Some(number) }
}

/// Like the comparison of a file in which one line changed and one is new.
fn lines() -> Vec<DiffLine> {
    vec![
        line(DiffKind::Same, 1, "Bread"),
        line(DiffKind::Removed, 2, "2 green apples"),
        line(DiffKind::Added, 2, "6 green apples"),
        line(DiffKind::Added, 3, "Cinnamon"),
        line(DiffKind::Same, 4, "Butter"),
    ]
}

/// The numbers and texts of both sides, row by row.
fn sides(part: &DiffPart) -> Vec<[String; 2]> {
    let side = |cell: &Option<DiffCell>| {
        let text = |it: &DiffCell| format!("{} {}", it.number.unwrap_or(0), it.pieces.join("/"));
        cell.as_ref().map(text).unwrap_or_default()
    };
    let rows = part.rows.iter().filter_map(|row| match &row.content {
        RowContent::Lines(cells) => Some(cells.each_ref().map(side)),
        _ => None,
    });
    rows.collect()
}

#[test]
fn old_and_new_lines_are_side_by_side_where_there_is_room() {
    let wide = DiffPart::new(&lines(), 800, &theme("shadcn"));
    let expected = [
        ["1 Bread", "1 Bread"],
        ["2 2 green apples", "2 6 green apples"],
        ["", "3 Cinnamon"],
        ["3 Butter", "4 Butter"],
    ];
    assert_eq!(sides(&wide), expected);
    let RowContent::Lines([Some(old), _]) = &wide.rows[1].content else { panic!() };
    assert_eq!(old.changed, 0..1, "only the number is another");

    let narrow = DiffPart::new(&lines(), 300, &theme("shadcn"));
    let left: Vec<_> = sides(&narrow).into_iter().map(|[left, _]| left).collect();
    let expected = ["1 Bread", "2 2 green apples", "2 6 green apples", "3 Cinnamon", "4 Butter"];
    assert_eq!(left, expected);
}

#[test]
fn a_row_with_one_more_cell_is_right_below_the_old_one() {
    let row = |kind, at: u32, end: &str| line(kind, at, &format!("shop {at},{end}"));
    let lines = [
        row(DiffKind::Removed, 1, ""),
        row(DiffKind::Removed, 2, ""),
        row(DiffKind::Added, 1, "Food"),
        row(DiffKind::Added, 2, "Stock"),
    ];
    let narrow = DiffPart::new(&lines, 300, &theme("shadcn"));
    let left: Vec<_> = sides(&narrow).into_iter().map(|[left, _]| left).collect();
    assert_eq!(left, ["1 shop 1,", "1 shop 1,Food", "2 shop 2,", "2 shop 2,Stock"]);
}

#[test]
fn a_new_file_has_one_column() {
    let new = vec![line(DiffKind::Added, 1, "a"), line(DiffKind::Added, 2, "b")];
    assert_eq!(DiffPart::new(&new, 800, &theme("shadcn")).columns, [800, 0]);
}

#[test]
fn a_long_line_goes_on_in_the_next_row() {
    let long = vec![line(DiffKind::Added, 1, &"0123456789".repeat(30)), lines().remove(0)];
    let part = DiffPart::new(&long, 400, &theme("win95"));
    assert!(part.rows[0].h > part.line_h * 2);
    assert_eq!(part.rows[1].y, part.rows[0].h);
}

#[test]
fn a_question_with_changes_shows_them_and_keeps_its_answers() {
    let mut many = lines();
    (0..500).for_each(|n| many.push(line(DiffKind::Added, n, "more")));
    for (lines, scrolls) in [(lines(), false), (many, true)] {
        let mut question = question("");
        if let UiNode::Permission { diff, .. } = &mut question {
            *diff = lines;
        }
        let desktop = Desktop { questions: vec![question], ..Desktop::default() };
        for theme in &Themes::built_in().all() {
            let layout = layout_desktop(&desktop, theme, &ViewState::default(), 1280, 720);
            let area = layout.find("q", "diff").unwrap().scroll_area().unwrap();
            assert_eq!(area.max > 0, scrolls, "{}", theme.id);
            let allow = layout.find("q", "allow").unwrap();
            assert_eq!(hit_center(&layout, allow), Some(Hit::Answer(ALLOW)));
        }
    }
}

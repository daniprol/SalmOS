//! Tables with other columns, as whole files.

use os_core::Line;
use os_core::document::columns::{insert_columns, remove_columns};
use os_core::document::looks::{CellLook, origin_of};

use crate::read;
use crate::tests::{after, file, p};

/// A table whose columns have these widths. Each cell has a color of its own.
fn table(widths: &[u32], rows: &[&[&str]]) -> String {
    let grid: String = widths.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect();
    let cell = |(w, text): (&u32, &&str)| {
        let props = format!(r#"<w:tcW w:w="{w}" w:type="dxa"/><w:shd w:fill="{w}"/>"#);
        format!("<w:tc><w:tcPr>{props}</w:tcPr>{}</w:tc>", p(text))
    };
    let row = |row: &&[&str]| {
        let cells: String = widths.iter().zip(*row).map(cell).collect();
        format!("<w:tr><w:trPr><w:cantSplit/></w:trPr>{cells}</w:tr>")
    };
    let rows: String = rows.iter().map(row).collect();
    let all: u32 = widths.iter().sum();
    let props = format!(r#"<w:tblPr><w:tblW w:w="{all}" w:type="dxa"/></w:tblPr>"#);
    format!("<w:tbl>{props}<w:tblGrid>{grid}</w:tblGrid>{rows}</w:tbl>")
}

fn insert(lines: &mut Vec<Line>, at: usize, count: usize) {
    *lines = insert_columns(lines, at, count).unwrap();
}

#[test]
fn a_new_column_is_like_its_neighbor_and_the_table_stays_as_wide() {
    let old = table(&[1000, 2000], &[&["a", "b"], &["c", "d"]]);
    let new = after(&old, |lines| {
        insert(lines, 1, 1);
        let mut row = lines[1].empty_row();
        row.text = "x\u{1f}y\u{1f}z".into();
        lines.push(row);
    });
    let new = new.unwrap();
    let grid = r#"<w:tblGrid><w:gridCol w:w="750"/><w:gridCol w:w="750"/><w:gridCol w:w="1500"/></w:tblGrid>"#;
    assert!(new.contains(grid) && new.contains(r#"<w:tblW w:w="3000" w:type="dxa"/>"#), "{new}");
    let cell = |w: u32, fill: u32, text: &str| {
        let props = format!(r#"<w:tcW w:w="{w}" w:type="dxa"/><w:shd w:fill="{fill}"/>"#);
        format!(
            "<w:tc><w:tcPr>{props}</w:tcPr>{}</w:tc>",
            if text.is_empty() { "<w:p></w:p>".into() } else { p(text) }
        )
    };
    for [a, b, c] in [["a", "", "b"], ["c", "", "d"], ["x", "y", "z"]] {
        let row = [cell(750, 1000, a), cell(750, 1000, b), cell(1500, 2000, c)].concat();
        let props = "<w:trPr><w:cantSplit/></w:trPr>";
        assert!(new.contains(&format!("<w:tr>{props}{row}</w:tr>")), "{new}");
    }
    let first = after(&old, |lines| insert(lines, 0, 2)).unwrap();
    assert_eq!(first.matches(r#"w:fill="1000""#).count(), 6, "{first}");
}

#[test]
fn a_column_goes_and_what_is_left_stays_as_it_was() {
    let old = table(&[1000, 2000, 500], &[&["a", "b", "c"], &["d", "e", "f"]]);
    let gone = |lines: &mut Vec<Line>| *lines = remove_columns(lines, 1..2).unwrap();
    let new = after(&old, gone).unwrap();
    assert_eq!(new, table(&[1000, 500], &[&["a", "c"], &["d", "f"]]));
    let same = after(&old, |lines| {
        insert(lines, 3, 1);
        *lines = remove_columns(lines, 3..4).unwrap();
    });
    assert_eq!(same.unwrap(), old);
}

#[test]
fn half_of_a_bookmark_stays_when_its_column_goes() {
    let (start, end) = (r#"<w:bookmarkStart w:id="1"/>"#, r#"<w:bookmarkEnd w:id="1"/>"#);
    let old = table(&[10, 20], &[&["a", "b"]]);
    let b = p("b");
    let gone = |lines: &mut Vec<Line>| *lines = remove_columns(lines, 1..2).unwrap();
    // It ends in the cell, behind its paragraph.
    let half = old.replacen("<w:p>", &format!("<w:p>{start}"), 1).replace(&b, &format!("{b}{end}"));
    let new = after(&half, gone).unwrap();
    assert!(new.contains(&format!("{end}</w:tr>")) && !new.contains(&b), "{new}");
    let whole = old.replace(&b, &format!("{start}{b}{end}"));
    assert!(!after(&whole, gone).unwrap().contains("bookmark"));
    // The same when the whole row goes.
    let row = [&half, &*p("x")].concat();
    let new = after(
        &row.replacen(start, "", 1).replacen("<w:tbl>", &format!("{start}<w:tbl>"), 1),
        |lines| drop(lines.remove(0)),
    );
    let new = new.unwrap();
    assert!(new.contains(start) && new.contains(end), "{new}");
}

#[test]
fn a_table_with_merged_cells_does_not_say_what_its_columns_are() {
    let old = table(&[10, 20], &[&["a", "b"], &["c", "d"]]);
    let knows = |text: &str| {
        let lines = read(&file(text)).unwrap().lines;
        lines.iter().all(|line| origin_of(&line.cells, 1) == Some(1))
    };
    assert!(knows(&old));
    assert!(!knows(&old.replacen("<w:shd", r#"<w:gridSpan w:val="2"/><w:shd"#, 1)));
    assert!(!knows(&old.replacen("<w:cantSplit/>", r#"<w:gridBefore w:val="1"/>"#, 1)));
    let refused = after(&old, |lines| {
        lines[0].cells.retain(|mark| !matches!(mark.look, CellLook::Origin(_)));
        lines[0].text.push('\u{1f}');
    });
    assert!(refused.is_err());
    let one_row =
        after(&old, |lines| lines[0] = insert_columns(&lines[..1], 1, 1).unwrap().remove(0));
    assert!(one_row.is_err(), "all rows have the same columns");
}

//! Widgets with rows as characters: lists, steps, tables and the two sides of a diff. `>` marks the
//! selected row.

use os_core::ui::StepItem;
use os_core::{DiffKind, UiNode};

use super::{Grid, draw_scroll, middle};
use crate::ui::layout::diff::{DiffCell, RowContent};
use crate::ui::layout::{DiffPart, Placed, RowsPart};
use crate::ui::rect::Rect;

/// Each item moves in by two spaces for each level that it is deeper.
pub(super) fn draw_list(grid: &mut Grid, placed: &Placed, part: &RowsPart) {
    let UiNode::List { items, notes, depths, selected_index, .. } = &*placed.node else { return };
    grid.sides(placed.rect);
    let mut lines = Vec::new();
    for (row, item) in items.iter().enumerate() {
        let depth = depths.get(row).copied().unwrap_or(0);
        lines.push("  ".repeat(depth.into()) + item);
    }
    draw_rows(grid, placed, part, *selected_index, |row, column| {
        if column == 0 { lines.get(row) } else { notes.get(row) }
    });
}

/// Each step says how far it is, what it is, and more about it.
pub(super) fn draw_steps(grid: &mut Grid, placed: &Placed, part: &RowsPart) {
    let UiNode::Steps { items, selected_index, .. } = &*placed.node else { return };
    grid.sides(placed.rect);
    let line = |item: &StepItem| {
        let indent = "  ".repeat(usize::from(item.depth));
        format!("{indent}{} {} {}", item.stage.word(), item.label, item.detail)
    };
    let lines: Vec<String> = items.iter().map(line).collect();
    draw_rows(grid, placed, part, *selected_index, |row, _| lines.get(row));
}

/// The headers above the rows.
pub(super) fn draw_table(grid: &mut Grid, placed: &Placed, part: &RowsPart) {
    let UiNode::Table { headers, rows, selected_index, .. } = &*placed.node else { return };
    grid.sides(placed.rect);
    for ((column, _), title) in part.columns.iter().zip(headers) {
        grid.text(column + 5, middle(part.header), title);
    }
    draw_rows(grid, placed, part, *selected_index, |row, column| {
        rows.get(row).and_then(|row| row.get(column))
    });
}

/// `text_of` gives the words in a row and a column.
fn draw_rows<'t>(
    grid: &mut Grid,
    placed: &Placed,
    part: &RowsPart,
    selected: Option<usize>,
    text_of: impl Fn(usize, usize) -> Option<&'t String>,
) {
    grid.clip = part.view.intersect(placed.clip);
    for (index, row) in &part.rows {
        for (column, (x, _)) in part.columns.iter().enumerate() {
            grid.text(x + 5, middle(*row), text_of(*index, column).map_or("", String::as_str));
        }
        if selected == Some(*index) {
            grid.text(row.x, middle(*row), ">");
        }
    }
    grid.clip = placed.clip;
    draw_scroll(grid, part.scroll.as_ref());
}

/// A file starts with `=`, and lines that are left out with `…`. The old side is on the left.
pub(super) fn draw_diff(grid: &mut Grid, rect: Rect, part: &DiffPart) {
    let Rect { x, y, .. } = rect;
    for row in &part.rows {
        let left = match &row.content {
            RowContent::File(text) => format!("= {text}"),
            RowContent::Skipped(text) => format!("  … {text}"),
            RowContent::Lines([left, right]) => {
                let right_x = x + part.columns[0];
                grid.text(right_x, y + row.y + part.line_h / 2, &diff_line(right.as_ref()));
                diff_line(left.as_ref())
            }
        };
        grid.text(x, y + row.y + part.line_h / 2, &left);
    }
}

/// `+` for an added line, `-` for a removed one.
fn diff_line(cell: Option<&DiffCell>) -> String {
    let Some(cell) = cell else { return String::new() };
    let sign = match cell.kind {
        DiffKind::Added => '+',
        DiffKind::Removed => '-',
        _ => ' ',
    };
    format!("{sign} {}", cell.pieces.first().map_or("", String::as_str))
}

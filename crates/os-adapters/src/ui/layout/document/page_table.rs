//! The rows of a table on a page. Each paragraph in a cell has rows of its own, so letters, the caret and what is
//! selected work there as everywhere else.

use std::ops::Range;
use std::rc::Rc;

use os_core::Line;
use os_core::document::cells::CELL;
use os_core::document::looks::{CellLook, Side};

use super::DocumentRow;
use super::letters::Letters;
use super::look::LineLook;
use crate::ui::rect::{Rect, px};

/// The space in a cell, at its sides and above and below.
const BESIDE: f32 = 7.0;
const ABOVE: f32 = 4.0;
/// How wide a letter is that a file counts the width of its cells in, for a text of this size.
const LETTER_W: f32 = 7.3;
const LETTER_SIZE: f32 = 14.0;
/// No cell gets smaller than so many letters, whatever the file says.
const LEAST_LETTERS: f32 = 3.0;

/// How wide the words of each cell can be, for a line that is a row of a table.
pub fn rooms_in_cells(line: &Line, look: &LineLook, room: i32) -> Vec<f32> {
    let count = line.text.matches(CELL).count() + 1;
    let places = places(line, count, look, room as f32);
    places.into_iter().map(|(_, w)| inner(w) as f32).collect()
}

fn inner(w: i32) -> i32 {
    (w - px(BESIDE * 2.0)).max(1)
}

/// The rows of a line that is a row of a table, with their places from its top left corner, and its height.
pub fn rows_in_cells(
    index: usize,
    line: &Line,
    letters: &Rc<Letters>,
    look: &LineLook,
    room: i32,
) -> (Vec<DocumentRow>, i32) {
    let cells = cells_of(letters);
    let mut rows = Vec::new();
    let mut h = 0;
    let places = places(line, cells.len(), look, room as f32);
    for (column, (cell, (x, w))) in cells.into_iter().zip(places).enumerate() {
        let inner = inner(w);
        let mut y = px(ABOVE);
        let align = share_of(side_of(line, column));
        let ranges = letters.wrap(cell, inner as f32, 0.0);
        for (range, is_last) in ranges {
            let left = letters.space_before(&range, inner as f32, align);
            let row_h = look.row_with(letters.picture_h(&range));
            let rect = Rect::new(x + px(BESIDE) + left, y, inner - left + px(BESIDE) - 1, row_h);
            y += row_h;
            rows.push(DocumentRow {
                line: index,
                letters: Some(letters.clone()),
                range,
                rect,
                words_h: look.row_h,
                is_last,
                font: look.font,
                cell: Some(Rect::new(x, 0, w, 0)),
            });
        }
        h = h.max(y + px(ABOVE));
    }
    rows.iter_mut().filter_map(|row| row.cell.as_mut()).for_each(|cell| cell.h = h);
    (rows, h)
}

/// The letters of each cell.
fn cells_of(letters: &Letters) -> Vec<Range<usize>> {
    let mut start = 0;
    let mut cells = Vec::new();
    for (at, _) in letters.breaks.iter().filter(|(_, sign)| *sign == CELL) {
        cells.push(start..*at);
        start = at + 1;
    }
    cells.push(start..letters.text.len());
    cells
}

/// Where each cell begins and how wide it is. Without a width for each, all have the same.
fn places(line: &Line, count: usize, look: &LineLook, room: f32) -> Vec<(i32, i32)> {
    let width = |column: usize| {
        let mut marks = line.cells.iter().filter(|mark| mark.has(column));
        marks.find_map(|mark| match mark.look {
            CellLook::Width(letters) => Some((letters as f32).max(LEAST_LETTERS)),
            _ => None,
        })
    };
    let widths: Option<Vec<f32>> = (0..count).map(width).collect();
    let letter_w = LETTER_W * look.font.size / LETTER_SIZE;
    let widths = match widths {
        Some(widths) => widths.into_iter().map(|letters| letters * letter_w).collect(),
        None => vec![room / count as f32; count],
    };
    let total: f32 = widths.iter().sum();
    let scale = (room / total.max(1.0)).min(1.0);
    let mut x = 0.0;
    let place = |w: f32| {
        let start = px(x);
        x += w * scale;
        (start, px(x) - start)
    };
    widths.into_iter().map(place).collect()
}

fn side_of(line: &Line, column: usize) -> Option<Side> {
    let mut marks = line.cells.iter().filter(|mark| mark.has(column));
    marks.find_map(|mark| match mark.look {
        CellLook::Side(side) => Some(side),
        _ => None,
    })
}

/// How much of the empty space is before a text on this side.
fn share_of(side: Option<Side>) -> f32 {
    match side {
        None | Some(Side::Left) => 0.0,
        Some(Side::Center) => 0.5,
        Some(Side::Right) => 1.0,
    }
}

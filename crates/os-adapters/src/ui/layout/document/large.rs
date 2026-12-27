//! Cells of a book that are several in one.

use os_core::document::cells::cells_of;
use os_core::document::looks::{comment_on, style_of};
use os_core::document::results::shown_in;
use os_core::{Block, Seen, Spot};

use super::DocumentRow;
use super::sheet::{CellText, Sheet};
use crate::ui::rect::Rect;

impl Sheet {
    /// Takes what large cells show out of their rows, because they are painted over all of their room.
    pub(super) fn find_large_cells(&mut self, seen: &Seen, rows: &[DocumentRow], row_h: i32) {
        let Some((first, last)) = rows.first().zip(rows.last()) else { return };
        let is_seen = |large: &Block| large.top <= last.line && large.bottom >= first.line;
        for large in seen.large_cells().into_iter().filter(is_seen) {
            let (Some((x, _)), Some((end, w))) = (
                self.columns.get(large.left),
                self.columns.get(large.right.min(self.columns.len() - 1)),
            ) else {
                continue;
            };
            // Each row of a book is one line, so they all have the same height.
            let y = first.rect.y + (large.top as i32 - first.line as i32) * row_h;
            let h = (large.bottom - large.top + 1) as i32 * row_h;
            let place = Rect::new(*x, y, end + w - x, h);
            let cells = rows.iter().position(|row| row.line == large.top);
            let cells = cells.and_then(|row| self.cells[row].as_mut());
            let cell = cells.and_then(|cells| cells.get_mut(large.left)).map(std::mem::take);
            // Its first row can be above the view.
            let cell = cell.unwrap_or_else(|| cell_in(seen, large.start()));
            self.large.push((large, place, cell));
        }
    }

    /// The cell that has the words of this one. It is another one when it is part of a large cell.
    pub fn whole_cell(&self, at: Spot) -> Spot {
        let large = self.large.iter().find(|(large, ..)| large.has(at));
        large.map_or(at, |(large, ..)| large.start())
    }
}

/// What a cell shows whose row is here, but not on the screen.
fn cell_in(seen: &Seen, at: Spot) -> CellText {
    let index = at.line.wrapping_sub(seen.first);
    let Some(line) = seen.lines.get(index) else { return CellText::default() };
    let shown = seen.results.get(index).and_then(|shown| shown_in(shown, at.letter));
    let separator = seen.table.as_ref().map_or(',', |table| table.separator);
    let words = || cells_of(&line.text, separator).into_iter().nth(at.letter).unwrap_or_default();
    CellText {
        text: shown.map_or_else(words, |shown| shown.text.clone()),
        kind: shown.map(|shown| shown.kind),
        style: style_of(&line.cells, at.letter),
        is_found: false,
        has_comment: comment_on(&line.cells, at.letter).is_some(),
    }
}

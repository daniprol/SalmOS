//! A document as a table: rows that all have the same height, and columns that go on beyond the edge.
//!
//! Only the rows on the screen are taken apart into cells, so a long file is as fast as a short one.

use os_core::document::cells::{cells_of, rows_of};
use os_core::document::text_of;
use os_core::{Block, Seen, TextStyle};
use os_look::Theme;

use super::{DocumentPlace, DocumentRow, DocumentState};
use crate::ui::font::text_width;
use crate::ui::layout::size::text_font;
use crate::ui::layout::text_area::{Lettering, TextArea};
use crate::ui::rect::{Rect, px};

/// Between the edge of a cell and its text.
pub const CELL_MARGIN: i32 = 8;
/// The narrowest column, and one that has nothing in it yet, in pixels.
const NARROWEST: f32 = 56.0;
const EMPTY_W: f32 = 96.0;
/// Empty columns after the last one, to write in.
const SPARE: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// The names of the columns, above the cells.
    pub heads: Rect,
    /// The left edge and the width of each column.
    pub columns: Vec<(i32, i32)>,
    /// What the cells of each row say. `None` for rows that are not here yet.
    pub cells: Vec<Option<Vec<String>>>,
    pub block: Block,
    /// The cell in which the person types.
    pub typed: Option<TextArea>,
}

/// How many columns somebody can go to.
pub fn column_count(seen: &Seen) -> usize {
    seen.table.as_ref().map_or(1, |table| table.widths.len() + SPARE)
}

impl Sheet {
    /// The columns, moved to the left as far as `place` says. With `shows` that column can be seen.
    pub(super) fn new(
        seen: &Seen,
        place: &mut DocumentPlace,
        state: &DocumentState,
        (heads, view): (Rect, Rect),
        theme: &Theme,
    ) -> Self {
        let widths = seen.table.iter().flat_map(|table| &table.widths);
        let letter = text_width(text_font(theme, TextStyle::Normal), "0");
        let widths = widths.map(|letters| {
            (*letters as i32 * letter + CELL_MARGIN * 2 + 2).max(px(theme.space(NARROWEST)))
        });
        let spare = std::iter::repeat_n(px(theme.space(EMPTY_W)), SPARE);
        let mut x = 0;
        let columns = widths.chain(spare).map(|w| {
            x += w;
            (x - w, w)
        });
        let mut columns: Vec<(i32, i32)> = columns.collect();
        let mut across = place.across.min(x - view.w).max(0);
        if state.view.shows_caret
            && let Some((x, w)) = columns.get(state.view.selection.to.letter)
        {
            across = across.max(x + w - view.w).min(*x);
        }
        place.across = across;
        columns.iter_mut().for_each(|(x, _)| *x += view.x - across);
        let block = state.view.selection.block();
        Sheet { heads, columns, cells: Vec::new(), block, typed: None }
    }

    /// The rows that show, and one above and one below them.
    pub(super) fn rows(
        &mut self,
        seen: &Seen,
        place: DocumentPlace,
        view: Rect,
        row_h: i32,
        theme: &Theme,
    ) -> Vec<DocumentRow> {
        let first = place.line.saturating_sub(1);
        let shown = (view.h / row_h.max(1)) as usize + 4;
        let end = (place.line + shown).min(seen.total);
        let known_end = seen.first + seen.lines.len();
        let separator = seen.table.as_ref().map_or(',', |table| table.separator);
        let row = |line: usize, count: usize| DocumentRow {
            line,
            letters: None,
            range: 0..0,
            rect: Rect {
                y: view.y - place.above + (line as i32 - place.line as i32) * row_h,
                h: count as i32 * row_h,
                ..view
            },
            is_last: true,
            font: text_font(theme, TextStyle::Normal),
        };
        let mut rows: Vec<DocumentRow> =
            (first..end.min(seen.first)).map(|line| row(line, 1)).collect();
        self.cells = vec![None; rows.len()];
        for lines in rows_of(&seen.lines, separator) {
            let line = seen.first + lines.start;
            if line >= end || line + lines.len() <= first {
                continue;
            }
            rows.push(row(line, lines.len()));
            self.cells.push(Some(cells_of(&text_of(&seen.lines[lines]), separator)));
        }
        for line in first.max(known_end)..end {
            rows.push(row(line, 1));
            self.cells.push(None);
        }
        rows
    }

    /// Where a cell is.
    pub fn cell(&self, row: &DocumentRow, column: usize) -> Option<Rect> {
        let (x, w) = *self.columns.get(column)?;
        Some(Rect { x, w, ..row.rect })
    }

    /// The column at a place, or the closest one.
    pub(super) fn column_at(&self, x: i32) -> usize {
        self.columns.partition_point(|(left, _)| *left <= x).saturating_sub(1)
    }

    /// Whether a row is in the selected block.
    pub fn has_row(&self, row: &DocumentRow, row_h: i32) -> bool {
        let end = row.line + (row.rect.h / row_h.max(1)).max(1) as usize;
        row.line <= self.block.bottom && end > self.block.top
    }

    /// Puts what the person types over its cell. A long text covers the cells beside it.
    pub(super) fn type_in(
        &mut self,
        cell: Rect,
        state: &DocumentState,
        view: Rect,
        row_h: i32,
        theme: &Theme,
    ) {
        let Some((text, caret)) = state.typed else { return };
        // Several lines are one here, with a sign for each line break. Each letter keeps its place.
        let text = text.replace('\n', "↵");
        let needs = text_width(text_font(theme, TextStyle::Normal), &text) + CELL_MARGIN * 2 + 2;
        let w = needs.max(cell.w).min(view.right() - cell.x).max(cell.w.min(view.w));
        let field = Rect { w, h: row_h, ..cell };
        let look = Lettering::plain(theme, TextStyle::Normal, (CELL_MARGIN, 0));
        let inside = Rect { x: field.x + 2, w: field.w - 4, ..field };
        let caret = state.is_focused.then_some(caret);
        self.typed = Some(TextArea::with_one_line(&text, field, inside, caret, look));
    }
}

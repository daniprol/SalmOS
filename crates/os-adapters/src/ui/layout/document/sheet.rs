//! A document as a table: rows that all have the same height, and columns that go on beyond the edge.
//!
//! Only the rows on the screen are taken apart into cells, so a long file is as fast as a short one.

use os_core::document::cells::{cells_of, rows_of};
use os_core::document::looks::{CellLook, CellStyle, comment_on, style_of};
use os_core::document::results::ShownKind;
use os_core::document::text_of;
use os_core::{Block, DocumentLook, MarkLook, Seen, TextStyle};
use os_look::Theme;

use super::{DocumentPart, DocumentPlace, DocumentRow, DocumentState};
use crate::ui::font::text_width;
use crate::ui::layout::size::text_font;
use crate::ui::layout::text_area::{Lettering, TextArea};
use crate::ui::rect::{Rect, px};

/// Between the edge of a cell and its text.
pub const CELL_MARGIN: i32 = 8;
/// The narrowest column, and one that has nothing in it yet, in pixels.
const NARROWEST: f32 = 56.0;
const EMPTY_W: f32 = 96.0;
/// Empty columns and rows after the last ones, to write in.
const SPARE_COLUMNS: usize = 10;
const SPARE_ROWS: usize = 100;
/// A small table has as many columns as the alphabet has letters.
const FEWEST: usize = 26;
/// The square at the corner of what is selected, which goes on with it in other cells.
pub const HANDLE: i32 = 7;
/// So close to the edge of a column, the mouse changes how wide it is.
const EDGE: i32 = 5;
/// A column never gets narrower by hand.
pub const LEAST_W: i32 = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// The names of the columns, above the cells.
    pub heads: Rect,
    /// The left edge and the width of each column.
    pub columns: Vec<(i32, i32)>,
    /// The number of each row, from 1.
    pub numbers: Vec<usize>,
    /// What the cells of each row show. `None` for rows that are not here yet.
    pub cells: Vec<Option<Vec<CellText>>>,
    /// How wide a digit is.
    letter: i32,
    pub block: Block,
    /// Cells that are several in one, with what they show. Those that show at least partly.
    pub large: Vec<(Block, Rect, CellText)>,
    /// The cell in which the person types.
    pub typed: Option<TextArea>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellText {
    pub text: String,
    /// Only for the result of a formula.
    pub kind: Option<ShownKind>,
    /// Only in a book.
    pub style: CellStyle,
    /// It has the words that somebody looks for.
    pub is_found: bool,
    /// People have written something about it.
    pub has_comment: bool,
}

/// How many columns somebody can go to.
pub fn column_count(seen: &Seen) -> usize {
    seen.table.as_ref().map_or(1, |table| (table.widths.len() + SPARE_COLUMNS).max(FEWEST))
}

/// How many lines somebody can go to. A table has room below its last row.
pub fn line_count(seen: &Seen, look: DocumentLook) -> usize {
    let has_room = look == DocumentLook::Table && seen.total > 0;
    seen.total + if has_room { SPARE_ROWS } else { 0 }
}

/// How wide a column is for so many letters.
fn width_of(letters: u32, letter: i32) -> i32 {
    (letters as i32).saturating_mul(letter) + CELL_MARGIN * 2 + 2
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
        let letter = text_width(text_font(theme, TextStyle::Normal), "0").max(1);
        let widths = seen.table.iter().flat_map(|table| &table.widths);
        let widths =
            widths.map(|letters| width_of(*letters as u32, letter).max(px(theme.space(NARROWEST))));
        let spare = std::iter::repeat(px(theme.space(EMPTY_W)));
        let marks = seen.table.as_ref().map_or(&[][..], |table| &table.columns);
        // What somebody chose for the columns of a book.
        let chosen = |column: usize| {
            let mut width = None;
            for mark in marks.iter().filter(|mark| mark.has(column)) {
                match mark.look {
                    CellLook::Hidden if !mark.is_all() => return Some(0),
                    CellLook::Width(letters) => width = Some(width_of(letters, letter)),
                    _ => {}
                }
            }
            width
        };
        let mut x = 0;
        let columns =
            widths.chain(spare).take(column_count(seen)).enumerate().map(|(column, w)| {
                let dragged = state.widths.and_then(|widths| widths.get(&column)).copied();
                let w = dragged.or_else(|| chosen(column)).unwrap_or(w);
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
        let selected = state.view.selection.block();
        let large = seen.large_cells().into_iter().filter(|large| large.touches(&selected));
        let block = large.fold(selected, |block, large| block.union(&large));
        let (numbers, cells) = (Vec::new(), Vec::new());
        Sheet { heads, columns, numbers, cells, letter, block, large: Vec::new(), typed: None }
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
        let end = (place.line + shown).min(line_count(seen, DocumentLook::Table));
        let known_end = seen.first + seen.lines.len();
        let separator = seen.table.as_ref().map_or(',', |table| table.separator);
        let row = |line: usize, count: usize| DocumentRow {
            words_h: row_h,
            cell: None,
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
        let mut number = seen.table.as_ref().map_or(0, |table| table.first_row) + 1;
        self.numbers =
            rows.iter().map(|row| number.saturating_sub(seen.first - row.line).max(1)).collect();
        for lines in rows_of(&seen.lines, separator) {
            let line = seen.first + lines.start;
            number += 1;
            if line >= end || line + lines.len() <= first {
                continue;
            }
            rows.push(row(line, lines.len()));
            self.numbers.push(number - 1);
            let results = seen.results.get(lines.start);
            let marks = &seen.lines[lines.start].cells;
            let cells = cells_of(&text_of(&seen.lines[lines.clone()]), separator).into_iter();
            let mut cells: Vec<CellText> =
                cells.map(|text| CellText { text, ..CellText::default() }).collect();
            for shown in results.into_iter().flatten() {
                cells.resize(cells.len().max(shown.column + 1), CellText::default());
                let cell = &mut cells[shown.column];
                (cell.text, cell.kind) = (shown.text.clone(), Some(shown.kind));
            }
            if let Some(end) = marks.iter().map(|mark| mark.to).max() {
                cells.resize(cells.len().max(end.min(self.columns.len())), CellText::default());
                for (column, cell) in cells.iter_mut().enumerate() {
                    cell.style = style_of(marks, column);
                    cell.has_comment = comment_on(marks, column).is_some();
                }
            }
            for mark in seen.colors.get(lines.start).into_iter().flatten() {
                if let Some(cell) =
                    cells.get_mut(mark.from).filter(|_| mark.look == MarkLook::Found)
                {
                    cell.is_found = true;
                }
            }
            self.cells.push(Some(cells));
        }
        for line in first.max(known_end)..end {
            rows.push(row(line, 1));
            self.numbers.push(number + line - known_end);
            // Below the last row there is only room.
            self.cells.push((line >= seen.total).then(Vec::new));
        }
        self.find_large_cells(seen, &rows, row_h);
        rows
    }

    /// Where a cell is.
    pub fn cell(&self, row: &DocumentRow, column: usize) -> Option<Rect> {
        let (x, w) = *self.columns.get(column)?;
        Some(Rect { x, w, ..row.rect })
    }

    /// How many letters have room in a column of this width.
    pub fn letters_in(&self, width: i32) -> u32 {
        ((width - CELL_MARGIN * 2 - 2 + self.letter / 2) / self.letter).max(1) as u32
    }

    /// The column at a place, or the closest one.
    pub(super) fn column_at(&self, x: i32) -> usize {
        self.columns.partition_point(|(left, _)| *left <= x).saturating_sub(1)
    }

    /// The column whose right edge is at a place in the heads.
    pub fn edge_at(&self, x: i32) -> Option<usize> {
        // The one on the left first, so that a column without any width can be found again.
        self.columns.iter().position(|(left, w)| (left + w - x).abs() <= EDGE)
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

impl DocumentPart {
    /// The box around the selected cells, as far as their rows are on the screen.
    pub fn chosen_cells(&self) -> Option<Rect> {
        let sheet = self.sheet.as_ref()?;
        let mut rows = self.rows.iter().filter(|row| sheet.has_row(row, self.row_h));
        let first = rows.next()?;
        let last = rows.next_back().unwrap_or(first);
        let right = sheet.block.right.min(sheet.columns.len().checked_sub(1)?);
        Some(sheet.cell(first, sheet.block.left)?.union(sheet.cell(last, right)?))
    }

    /// The square at the corner of the selected cells, when this corner is on the screen.
    pub fn handle(&self) -> Option<Rect> {
        let sheet = self.sheet.as_ref().filter(|sheet| sheet.typed.is_none())?;
        let last = self.rows.iter().rfind(|row| sheet.has_row(row, self.row_h))?;
        let end = last.line + (last.rect.h / self.row_h.max(1)).max(1) as usize;
        let is_here = sheet.block.bottom < end && sheet.block.right < sheet.columns.len();
        let chosen = self.chosen_cells().filter(|_| is_here && self.caret.is_some())?;
        let (x, y) = (chosen.right() - HANDLE / 2 - 1, chosen.bottom() - HANDLE / 2 - 1);
        Some(Rect::new(x, y, HANDLE, HANDLE))
    }
}

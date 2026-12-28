//! A table as cells: what a selection of them holds, where a key goes from one, and what a
//! formula calls them.

use std::ops::Range;

use os_core::document::cells::{CELL, cells_of, rows_of};
use os_core::document::large::written_behind;
use os_core::document::looks::CellLook;
use os_core::document::text_of;
use os_core::{Block, DocumentLook, Seen, Selection, Spot, Step};

use super::editing::Done;
use crate::ui::layout::{column_count, line_count};

/// Somebody who works in a table.
pub(super) struct Cells<'s> {
    seen: &'s Seen,
    pub selection: Selection,
}

impl<'s> Cells<'s> {
    pub fn new(seen: &'s Seen, selection: Selection) -> Self {
        Cells { seen, selection }
    }

    pub fn put(&self, copied: &str) -> Done {
        let rows = self.seen.rows();
        let put = rows.and_then(|rows| rows.put(self.selection, copied));
        // The OS says why that can't be.
        let is_seen = |(step, _): &(Step, Selection)| {
            let Seen { lines, first, .. } = self.seen;
            !self.seen.is_book() || written_behind(lines, *first, step, CELL).is_none()
        };
        match put.filter(is_seen) {
            Some((Step::Lines { old, new, .. }, selection)) if old == new => Done::Moved(selection),
            Some((step, selection)) => Done::Changed(step, selection),
            None => Done::Beyond(copied.into()),
        }
    }

    /// What the selected cells show, for the clipboard, and what they say.
    pub fn copy(&self) -> Option<(String, String)> {
        let rows = self.seen.rows()?;
        let shown = |line, column| Some(self.seen.result(line, column)?.text.clone());
        Some((rows.copy(self.selection, shown)?, rows.copy(self.selection, |_, _| None)?))
    }

    /// The large cell that a cell is part of.
    pub fn large_at(&self, at: Spot) -> Option<Block> {
        self.seen.large_cells().into_iter().find(|large| large.has(at))
    }

    /// Whether the cell with the keyboard has a look already.
    pub fn has_look(&self, look: &CellLook) -> bool {
        let at = self.selection.to;
        let marks = self.seen.line(at.line).map(|line| &line.cells);
        marks
            .is_some_and(|marks| marks.iter().any(|mark| mark.has(at.letter) && mark.look == *look))
    }

    /// What the cell with the keyboard says.
    pub fn text(&self) -> String {
        let at = self.selection.to;
        let row = self.rows().into_iter().find(|row| row.contains(&at.line));
        row.and_then(|row| self.cells(row).into_iter().nth(at.letter)).unwrap_or_default()
    }

    /// The lines of the rows that are here.
    fn rows(&self) -> Vec<Range<usize>> {
        let Seen { first, lines, table, .. } = self.seen;
        let rows = table.iter().flat_map(|table| rows_of(lines, table.separator));
        rows.map(|row| first + row.start..first + row.end).collect()
    }

    fn cells(&self, row: Range<usize>) -> Vec<String> {
        let (seen, first) = (self.seen, self.seen.first);
        let separator = seen.table.as_ref().map_or(',', |table| table.separator);
        cells_of(&text_of(&seen.lines[row.start - first..row.end - first]), separator)
    }

    /// The cell that is so many rows further down and columns to the right.
    pub fn beside(&self, down: isize, right: isize) -> Spot {
        let mut at = self.selection.to;
        if let Some(large) = self.large_at(at) {
            at.line = if down > 0 { large.bottom } else { at.line };
            at.letter = if right > 0 { large.right } else { at.letter };
        }
        let last = column_count(self.seen) - 1;
        let letter = at.letter.saturating_add_signed(right).min(last);
        let rows = self.rows();
        let row = rows.iter().position(|row| row.contains(&at.line));
        let row = row.and_then(|row| rows.get(row.checked_add_signed(down)?));
        // Most rows have one line, and those that are not here can't say more.
        let far =
            at.line.saturating_add_signed(down).min(line_count(self.seen, DocumentLook::Table) - 1);
        Spot { line: row.map_or(far, |row| row.start), letter }
    }

    /// The last row and the last column that have something.
    pub fn end(&self) -> Spot {
        let columns = self.seen.table.as_ref().map_or(1, |table| table.widths.len());
        Spot { line: self.seen.total.saturating_sub(1), letter: columns.max(1) - 1 }
    }

    /// The number of the row that a line is in, from 0. `None` for lines above those that are here.
    pub fn row_number(&self, line: usize) -> Option<usize> {
        let first = self.seen.table.as_ref()?.first_row;
        let rows = self.rows();
        let end = self.seen.first + self.seen.lines.len();
        match rows.iter().position(|row| row.contains(&line)) {
            Some(index) => Some(first + index),
            None => Some(first + rows.len() + line.checked_sub(end)?),
        }
    }

    /// What a formula calls some cells.
    pub fn name(&self, selection: Selection) -> Option<String> {
        let block = selection.block();
        let (top, bottom) = (self.row_number(block.top)?, self.row_number(block.bottom)?);
        Some(Block { top, bottom, ..block }.name())
    }
}

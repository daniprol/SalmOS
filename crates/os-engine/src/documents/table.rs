//! A document as a table: what a widget has to know about the whole file, and what is selected in it.

use os_core::document::cells::{self, cells_of, rows_of, separator_of};
use os_core::document::{Rows, TableShape, selected_text, text_of};
use os_core::{DocumentLook, Selection};

use super::Document;

/// So many lines decide how wide the columns are, so they don't move while somebody scrolls.
const LINES_TO_MEASURE: usize = 1000;
/// Longer cells are cut on the screen, in letters.
const WIDEST: usize = 40;
/// A file with more is no table that a person can use, and maybe an attack.
const MOST_COLUMNS: usize = 2000;

impl Document {
    /// All of it as rows.
    pub(super) fn rows(&self) -> Rows<'_> {
        let (lines, separator) = (self.lines(), self.separator());
        Rows { lines, first: 0, total: lines.len(), separator }
    }

    pub(super) fn table_shape(&self) -> TableShape {
        let separator = self.separator();
        let lines = self.lines();
        // Dates and names are as wide at the start as in the middle, but numbers of rows grow.
        let end = self.start_of_row(lines.len().saturating_sub(LINES_TO_MEASURE / 2));
        let start = &lines[..lines.len().min(LINES_TO_MEASURE)];
        let mut widths: Vec<usize> = Vec::new();
        for lines in [start, &lines[end.max(start.len())..]] {
            for row in rows_of(lines, separator) {
                let cells = cells_of(&text_of(&lines[row]), separator);
                widths.resize(widths.len().max(cells.len().min(MOST_COLUMNS)), 0);
                for (width, cell) in widths.iter_mut().zip(&cells) {
                    let longest = cell.lines().map(|line| line.chars().count()).max();
                    *width = longest.unwrap_or(0).min(WIDEST).max(*width);
                }
            }
        }
        TableShape { separator, widths }
    }

    /// The first line of the row that a line is in, because a cell can have several lines.
    pub(super) fn start_of_row(&self, line: usize) -> usize {
        cells::start_of_row(self.lines(), self.separator(), line)
    }

    /// The text of a selection.
    pub(super) fn selected(&self, selection: Selection, look: DocumentLook) -> Option<String> {
        match look {
            DocumentLook::Table => self.rows().copy(selection),
            _ => selected_text(self.lines(), 0, selection),
        }
    }

    fn separator(&self) -> char {
        self.lines().first().map_or(',', |line| separator_of(&line.text))
    }
}

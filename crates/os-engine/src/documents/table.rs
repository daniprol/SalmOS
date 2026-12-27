//! A document as a table: what a widget has to know about the whole file, and what is selected in it.
//!
//! - [`changes`]: the steps for new rows, for columns that go away, and so on.
//! - [`filling`]: going on with some cells in others.
//! - [`reading`]: what is in cells that somebody names.
//! - [`sorting`]: another order of the rows.

mod changes;
#[cfg(test)]
mod changes_tests;
mod filling;
mod reading;
mod sorting;

use os_core::document::cells::{self, cells_of, rows_of, separator_of};
use os_core::document::content::{Content, has_comma, meaning};
use os_core::document::results::shown_in;
use os_core::document::{Block, Rows, TableShape, selected_text, text_of};
use os_core::{DocumentLook, OsError, Selection, Spot, Step, TableChange};
use serde_json::{Value, json};

use self::changes::steps_for;
use self::reading::{Part, Table, value_of};
use super::Document;

/// So many lines decide how wide the columns are, so they don't move while somebody scrolls.
const LINES_TO_MEASURE: usize = 1000;
/// Longer cells are cut on the screen, in letters.
const WIDEST: usize = 40;
/// A longer text goes on over the empty cell after it, so its column doesn't have to be wider.
const WIDE_WITH_ROOM: usize = 16;
/// The most cells that an app gets at once.
const MOST_VALUES: usize = 20_000;
/// A file with more is no table that a person can use, and maybe an attack.
const MOST_COLUMNS: usize = 2000;

impl Document {
    /// All of it as rows.
    pub(super) fn rows(&self) -> Rows<'_> {
        let (lines, separator) = (self.lines(), self.separator());
        Rows { lines, first: 0, total: lines.len(), separator }
    }

    /// `first_row` is that of the first line which the widget gets.
    pub(super) fn table_shape(&self, first_row: usize) -> TableShape {
        let separator = self.separator();
        let lines = self.lines();
        let start = &lines[..lines.len().min(LINES_TO_MEASURE)];
        // Dates and names are as wide at the start as in the middle, but numbers of rows grow.
        let end =
            self.start_of_row(lines.len().saturating_sub(LINES_TO_MEASURE / 2)).0.max(start.len());
        let mut widths: Vec<usize> = Vec::new();
        for (first, lines) in [(0, start), (end.min(lines.len()), &lines[end.min(lines.len())..])] {
            for row in rows_of(lines, separator) {
                let results = self.calculated.results.get(first + row.start);
                let mut cells = cells_of(&text_of(&lines[row]), separator);
                for shown in results.into_iter().flatten() {
                    cells.resize(cells.len().max(shown.column + 1), String::new());
                    cells[shown.column].clone_from(&shown.text);
                }
                widths.resize(widths.len().max(cells.len().min(MOST_COLUMNS)), 0);
                for (column, (width, cell)) in widths.iter_mut().zip(&cells).enumerate() {
                    let longest = cell.lines().map(|line| line.chars().count()).max().unwrap_or(0);
                    let has_room = cells.get(column + 1).is_none_or(String::is_empty)
                        && longest > WIDE_WITH_ROOM
                        && matches!(meaning(cell, has_comma(separator)).0, Content::Text(_));
                    let most = if has_room { WIDE_WITH_ROOM } else { WIDEST };
                    *width = longest.min(most).max(*width);
                }
            }
        }
        TableShape { separator, first_row, widths }
    }

    /// The steps for what somebody wants from this table.
    pub(super) fn steps_for(&self, changes: &[TableChange]) -> Result<Vec<Step>, OsError> {
        steps_for(self.lines(), self.separator(), &self.calculated.results, changes)
    }

    pub(super) fn table(&self) -> Table<'_> {
        Table { lines: self.lines(), separator: self.separator() }
    }

    /// What some cells mean, such as `B2:C5`: numbers, texts, and the results of formulas.
    pub(super) fn values(&self, at: &str) -> Result<Vec<Vec<Value>>, OsError> {
        let table = self.table();
        let part = table.part(at)?;
        if part.rows.len().saturating_mul(part.columns.len()) > MOST_VALUES {
            return Err(OsError::Invalid(format!("read at most {MOST_VALUES} cells at once")));
        }
        let rows = table.contents(&self.calculated.results, part);
        Ok(rows.map(|row| row.into_iter().map(value_of).collect()).collect())
    }

    /// What an app wants to know about the selected cells: `cells` is their name, `cell` the one with the
    /// keyboard, and `numbers` what the numbers in them come to.
    pub(super) fn about_selected(&self, selection: Selection) -> Value {
        let row = |line: usize| match line.checked_sub(self.lines().len()) {
            // Below the last row there is room for others.
            Some(below) => self.table().rows().len() + below,
            None => self.start_of_row(line).1,
        };
        let block = selection.block();
        let block = Block { top: row(block.top), bottom: row(block.bottom), ..block };
        let caret = Spot { line: row(selection.to.line), ..selection.to };
        let name = Block::from(caret).name();
        let mut about = json!({ "cells": block.name(), "cell": { "name": name } });
        let table = self.table();
        if let Some(lines) = table.rows().get(caret.line) {
            let words = table.cells(lines).into_iter().nth(caret.letter).unwrap_or_default();
            let shown = self.calculated.results.get(lines.start);
            let shown = shown.and_then(|shown| shown_in(shown, caret.letter));
            about["cell"]["shown"] = json!(shown.map_or(&words, |shown| &shown.text));
            about["cell"]["text"] = json!(words);
        }
        let part = Part { rows: block.top..block.bottom + 1, columns: block.left..block.right + 1 };
        let contents = table.contents(&self.calculated.results, part).flatten();
        let numbers = contents.filter_map(|content| match content {
            Content::Number(number) => Some(number),
            _ => None,
        });
        let (mut count, mut sum) = (0, 0.0);
        let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
        for number in numbers {
            (count, sum) = (count + 1, sum + number);
            (min, max) = (min.min(number), max.max(number));
        }
        if count > 0 {
            let average = sum / f64::from(count);
            about["numbers"] =
                json!({ "count": count, "sum": sum, "average": average, "min": min, "max": max });
        }
        about
    }

    /// The first line of the row that a line is in, because a cell can have several lines, and its number.
    pub(super) fn start_of_row(&self, line: usize) -> (usize, usize) {
        cells::start_of_row(self.lines(), self.separator(), line)
    }

    /// The text of a selection.
    pub(super) fn selected(&self, selection: Selection, look: DocumentLook) -> Option<String> {
        match look {
            DocumentLook::Table => self.rows().copy(selection),
            _ => selected_text(self.lines(), 0, selection),
        }
    }

    pub(super) fn separator(&self) -> char {
        self.lines().first().map_or(',', |line| separator_of(&line.text))
    }
}

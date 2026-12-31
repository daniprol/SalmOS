//! A document as a table: what a widget has to know about the whole file, and what is selected in it.
//!
//! - [`by_example`]: the rest of a column, filled the way the person began it.
//! - [`without_model`]: the cells of it that plain code can do.
//! - [`changes`]: the steps for new rows, for columns that go away, and so on.
//! - [`finding`]: words in cells.
//! - [`charts`]: the charts of an Excel file.
//! - [`filling`]: going on with some cells in others.
//! - [`reading`]: what is in cells that somebody names.
//! - [`shifting`]: rows and columns that come and go.
//! - [`sorting`]: another order of the rows.
//! - [`styling`]: what cells look like, and the names of sheets.

#[cfg(test)]
mod book_tests;
mod by_example;
mod changes;
#[cfg(test)]
mod changes_tests;
mod charts;
mod filling;
mod finding;
mod reading;
mod shifting;
mod sorting;
mod styling;
mod without_model;

use os_core::document::cells::{cells_of, rows_of};
use os_core::document::content::{Content, has_comma, meaning};
use os_core::document::looks::{CellLook, comment_on, style_of};
use os_core::document::results::shown_in;
use os_core::document::sheets::{Sheet, is_book, sheet_named, sheets_of, split_sheet};
use os_core::document::{Block, Rows, TableShape, selected_lines, selected_text, text_of};
use os_core::{DocumentLook, Line, OsError, Selection, Spot, Step, TableChange};
use serde_json::{Value, json};

pub(crate) use self::by_example::AskedRow;
pub(super) use self::by_example::named;
use self::changes::steps_for;
pub(super) use self::finding::{mark_cells, places_in, replace_in};
use self::reading::Part;
pub(crate) use self::reading::{Table, sheet_in};
pub(super) use self::styling::check_large_cells;
use super::Document;

/// So many lines decide how wide the columns are, so they don't move while somebody scrolls.
const LINES_TO_MEASURE: usize = 1000;
/// Longer cells are cut on the screen, in letters.
const WIDEST: usize = 40;
/// A longer text goes on over the empty cell after it, so its column doesn't have to be wider.
const WIDE_WITH_ROOM: usize = 16;
/// The most cells that an app gets at once.
const MOST_VALUES: usize = 20_000;
/// The most columns whose widths are measured. A file with more is no table that a person can use, and maybe
/// an attack.
const MEASURED_COLUMNS: usize = 2000;

impl Document {
    /// All rows of a sheet. An empty name is the first one, and a CSV file has only that.
    pub(super) fn rows(&self, sheet: &str) -> Result<Rows<'_>, OsError> {
        let Table { lines, separator, .. } = self.table(sheet)?;
        Ok(Rows { lines, first: 0, total: lines.len(), separator })
    }

    pub(super) fn table(&self, sheet: &str) -> Result<Table<'_>, OsError> {
        Ok(Table::of(self.lines(), &sheet_in(self.lines(), sheet)?))
    }

    /// `first_row` is that of the first line which the widget gets.
    pub(super) fn table_shape(&self, sheet: &Sheet, first_row: usize) -> TableShape {
        let table = Table::of(self.lines(), sheet);
        let (lines, separator) = (table.lines, table.separator);
        let title = sheet.title.and_then(|title| self.lines().get(title));
        let columns = title.map(|title| title.cells.clone()).unwrap_or_default();
        let start = &lines[..lines.len().min(LINES_TO_MEASURE)];
        // Dates and names are as wide at the start as in the middle, but numbers of rows grow.
        let end = table.start_of_row(lines.len().saturating_sub(LINES_TO_MEASURE / 2)).0;
        let end = end.max(start.len()).min(lines.len());
        let mut widths: Vec<usize> = Vec::new();
        for (first, lines) in [(0, start), (end, &lines[end..])] {
            for row in rows_of(lines, separator) {
                let results = self.calculated.results.get(table.first + first + row.start);
                let mut cells = cells_of(&text_of(&lines[row]), separator);
                for shown in results.into_iter().flatten() {
                    cells.resize(cells.len().max(shown.column + 1), String::new());
                    cells[shown.column].clone_from(&shown.text);
                }
                widths.resize(widths.len().max(cells.len().min(MEASURED_COLUMNS)), 0);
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
        TableShape { separator, first_row, widths, columns }
    }

    /// The steps for what somebody wants from this table. Names of cells without a sheet are about `home`.
    pub(crate) fn steps_for(
        &self,
        home: &str,
        changes: &[TableChange],
    ) -> Result<Vec<Step>, OsError> {
        steps_for(self.lines(), home, &self.calculated.results, changes)
    }

    /// What some cells mean, such as `B2:C5` or `Prices!B:B`: numbers, texts, days, and the results of formulas.
    pub(super) fn values(&self, at: &str) -> Result<Vec<Vec<Value>>, OsError> {
        let (sheet, at) = split_sheet(at);
        let table = self.table(sheet.as_deref().unwrap_or_default())?;
        let part = table.part(at)?;
        if part.rows.len().saturating_mul(part.columns.len()) > MOST_VALUES {
            return Err(OsError::Invalid(format!("read at most {MOST_VALUES} cells at once")));
        }
        Ok(table.values(&self.calculated.results, part).collect())
    }

    /// The names of the sheets of a book, and which one of them a widget shows.
    pub(super) fn about_sheets(&self, shown: &str) -> Value {
        if !is_book(self.lines()) {
            return json!({});
        }
        let sheets = sheets_of(self.lines());
        let about = sheets.iter().map(|sheet| {
            json!({ "name": sheet.name(self.lines()), "hidden": is_hidden(self.lines(), sheet) })
        });
        let shown = sheet_named(self.lines(), Some(shown)).or(sheets.first().cloned());
        let shown = shown.map_or("", |sheet| sheet.name(self.lines()));
        let mut about = json!({ "sheets": about.collect::<Vec<_>>(), "sheet": shown });
        let charts = self.about_charts(shown);
        if !charts.is_empty() {
            about["charts"] = charts.into();
        }
        about
    }

    /// What an app wants to know about the selected cells: `cells` is their name, `cell` the one with the
    /// keyboard, and `numbers` what the numbers in them come to.
    pub(super) fn about_selected(&self, sheet: &str, selection: Selection) -> Value {
        let Ok(table) = self.table(sheet) else { return json!({}) };
        let row = |line: usize| match line.checked_sub(table.lines.len()) {
            // Below the last row there is room for others.
            Some(below) => table.rows().len() + below,
            None => table.start_of_row(line).1,
        };
        let block = selection.block();
        let block = Block { top: row(block.top), bottom: row(block.bottom), ..block };
        let caret = Spot { line: row(selection.to.line), ..selection.to };
        let name = Block::from(caret).name();
        let mut about = json!({ "cells": block.name(), "cell": { "name": name } });
        if let Some(lines) = table.rows().get(caret.line) {
            let words = table.cells(lines).into_iter().nth(caret.letter).unwrap_or_default();
            let shown = self.calculated.results.get(table.first + lines.start);
            let shown = shown.and_then(|shown| shown_in(shown, caret.letter));
            about["cell"]["shown"] = json!(shown.map_or(&words, |shown| &shown.text));
            about["cell"]["text"] = json!(words);
            let looks = style_of(&table.lines[lines.start].cells, caret.letter).looks();
            if !looks.is_empty() {
                about["cell"]["looks"] = json!(looks);
            }
            if let Some(comment) = comment_on(&table.lines[lines.start].cells, caret.letter) {
                about["cell"]["comment"] = json!(comment);
            }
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

    /// The text of a selection.
    pub(super) fn selected(
        &self,
        sheet: &str,
        selection: Selection,
        look: DocumentLook,
    ) -> Option<String> {
        match look {
            DocumentLook::Table => self.rows(sheet).ok()?.copy(selection, |_, _| None),
            _ if self.is_rich() => self.selected_as(selection, Line::in_words),
            _ => selected_text(self.lines(), 0, selection),
        }
    }

    fn selected_as(&self, selection: Selection, text: fn(&Line) -> String) -> Option<String> {
        let lines = selected_lines(self.lines(), 0, selection)?;
        Some(lines.iter().map(text).collect::<Vec<_>>().join("\n"))
    }

    /// The same for the clipboard, with results in the place of formulas, because other programs want those.
    pub(super) fn copied(
        &self,
        sheet: &str,
        selection: Selection,
        look: DocumentLook,
    ) -> Option<String> {
        if look != DocumentLook::Table && self.is_rich() {
            return self.selected_as(selection, Line::copied);
        }
        if look != DocumentLook::Table {
            return self.selected(sheet, selection, look);
        }
        let first = self.table(sheet).ok()?.first;
        let shown = |line: usize, column: usize| {
            let shown = shown_in(self.calculated.results.get(first + line)?, column)?;
            Some(shown.text.clone())
        };
        self.rows(sheet).ok()?.copy(selection, shown)
    }
}

fn is_hidden(lines: &[Line], sheet: &Sheet) -> bool {
    let title = sheet.title.and_then(|title| lines.get(title));
    let marks = title.map(|title| &title.cells);
    marks.into_iter().flatten().any(|it| it.look == CellLook::Hidden && it.is_all())
}

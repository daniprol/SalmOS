//! What is in the cells of a table, by the names that people use for them.

use std::ops::Range;

use os_core::document::cells::{cells_of, rows_of, start_of_row};
use os_core::document::content::{Content, has_comma, meaning};
use os_core::document::results::{ShownCell, shown_in};
use os_core::document::sheets::{Sheet, separator_in, sheet_named};
use os_core::document::{Named, text_of};
use os_core::{Line, OsError, tr, tr_with};
use serde_json::{Value, json};

/// Nobody needs a cell further away from all others, and every row between is a line of the file.
const FURTHEST: usize = 10_000;
/// As many columns as Excel has.
const EXCEL_COLUMNS: usize = 16_384;

/// The rows of a CSV file, or of one sheet of a book.
#[derive(Clone, Copy)]
pub struct Table<'l> {
    pub lines: &'l [Line],
    pub separator: char,
    /// The place of the first of them in the document.
    pub first: usize,
}

/// Rows and columns, each without the one after the last.
pub struct Part {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
}

impl<'l> Table<'l> {
    /// `lines` is the whole document.
    pub fn of(lines: &'l [Line], sheet: &Sheet) -> Self {
        let separator = separator_in(lines);
        Table { lines: &lines[sheet.rows.clone()], separator, first: sheet.rows.start }
    }

    /// The lines of each row, counted from the first one here.
    pub fn rows(&self) -> Vec<Range<usize>> {
        rows_of(self.lines, self.separator)
    }

    /// The first line of the row that a line is in, because a cell can have several lines, and its number.
    pub fn start_of_row(&self, line: usize) -> (usize, usize) {
        start_of_row(self.lines, self.separator, line)
    }

    pub fn cells(&self, row: &Range<usize>) -> Vec<String> {
        cells_of(&text_of(&self.lines[row.clone()]), self.separator)
    }

    /// How many columns the longest row has.
    pub fn width(&self, rows: &[Range<usize>]) -> usize {
        rows.iter().map(|row| self.cells(row).len()).max().unwrap_or(1)
    }

    /// What a name is about. Whole columns end with the last row, and whole rows with the last column.
    pub fn part(&self, name: &str) -> Result<Part, OsError> {
        let unknown = || {
            OsError::Invalid(tr_with(
                "“{name}” is not the name of cells, such as B2 or B2:C5",
                &[("name", &name)],
            ))
        };
        let named = Named::parse(name).ok_or_else(unknown)?;
        let rows = self.rows();
        let end = |both: (usize, usize)| both.0..both.1 + 1;
        let part = Part {
            rows: named.rows.map_or(0..rows.len(), end),
            columns: named.columns.map_or_else(|| 0..self.width(&rows), end),
        };
        if part.rows.end > rows.len() + FURTHEST || part.columns.end > EXCEL_COLUMNS {
            return Err(OsError::Invalid(tr("this is too far away from the other cells").into()));
        }
        Ok(part)
    }

    /// What some cells mean, row by row, with the results of formulas. `results` are those of the whole document.
    pub fn contents<'t>(
        &'t self,
        results: &'t [Vec<ShownCell>],
        part: Part,
    ) -> impl Iterator<Item = Vec<Content>> + 't {
        let rows = self.rows().into_iter().take(part.rows.end).skip(part.rows.start);
        rows.map(move |row| {
            let cells = self.cells(&row);
            let shown = results.get(self.first + row.start);
            let words = |column| {
                let shown = shown.and_then(|shown| shown_in(shown, column));
                shown.map(ShownCell::value).or(cells.get(column).map(String::as_str))
            };
            let content = |column| {
                words(column).map_or(Content::Empty, |it| meaning(it, has_comma(self.separator)).0)
            };
            part.columns.clone().map(content).collect()
        })
    }
}

/// The sheet with this name, or the first one.
pub fn sheet_in(lines: &[Line], name: &str) -> Result<Sheet, OsError> {
    let unknown = || tr_with("there is no sheet called “{name}”", &[("name", &name)]);
    sheet_named(lines, Some(name)).ok_or_else(|| OsError::Invalid(unknown()))
}

/// The content as an app gets it. A formula without a result is its words.
pub fn value_of(content: Content) -> Value {
    match content {
        Content::Empty => json!(""),
        Content::Number(number) => json!(number),
        Content::Text(text) | Content::Error(text) => json!(text),
        Content::Bool(is_true) => json!(is_true),
        Content::Formula(formula) => json!(format!("={formula}")),
    }
}

//! The rest of a column, filled the way the person began it. Formulas and numbers that count on need no model. What a
//! model has to do is only which words belong into which row: it gets the rows, and its answer becomes cells here.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use os_core::document::cells::{BREAK, cells_of, with_cell};
use os_core::document::column_name;
use os_core::document::content::{Content, has_comma, meaning};
use os_core::document::sheets::split_sheet;
use os_core::{Fill, FilledRow, OsError, Step, TableChange, tr};
use serde_json::{Value, json};

use super::changes::Work;
use super::reading::{Part, Table};
use super::sorting::{ROWS_TO_COMPARE, block_around, has_names};
use super::without_model::{dragged, empty_ones};
use crate::documents::Document;

/// So many rows at once. Whoever has more fills them in several times, and can look at each part.
const MOST_ROWS: usize = 400;
/// More examples say nothing new.
const MOST_EXAMPLES: usize = 100;

/// What has to happen for a [`Fill`]. Rows and columns count from 0.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct ToFill {
    /// What needs no model. It is done first.
    pub changes: Vec<TableChange>,
    /// The columns for a model. None when there is nothing to ask.
    pub columns: Vec<usize>,
    /// The row above, or the first one, when it looks as if it had the names of the columns.
    pub(super) names: Option<usize>,
    pub(super) examples: Vec<usize>,
    pub(super) rest: Vec<usize>,
    /// How many rows wait for another time.
    pub left: usize,
}

/// A row that a model was asked about, as it was then.
#[derive(Debug, Clone, PartialEq)]
pub struct AskedRow {
    pub row: usize,
    pub words: Vec<String>,
}

/// All rows of a table as words.
pub(super) struct Words {
    pub(super) rows: Vec<Vec<String>>,
    pub(super) has_comma: bool,
}

impl Words {
    pub(super) fn of(table: &Table) -> Self {
        let rows = table.rows().iter().map(|row| table.cells(row)).collect();
        Words { rows, has_comma: has_comma(table.separator) }
    }

    pub(super) fn at(&self, row: usize, column: usize) -> &str {
        self.rows.get(row).and_then(|row| row.get(column)).map_or("", String::as_str)
    }

    /// Whether the other cells of the row say anything.
    pub(super) fn has_others(&self, row: usize, columns: &Range<usize>) -> bool {
        let cells = self.rows.get(row).into_iter().flatten().enumerate();
        cells.into_iter().any(|(at, cell)| !columns.contains(&at) && !cell.trim().is_empty())
    }

    pub(super) fn is_number(&self, words: &str) -> bool {
        matches!(meaning(words, self.has_comma).0, Content::Number(_))
    }

    pub(super) fn may_be_names(&self, rows: Range<usize>) -> bool {
        let first = self.rows.get(rows).unwrap_or_default().iter().take(ROWS_TO_COMPARE);
        let first = first.map(|row| row.iter().map(|it| meaning(it, self.has_comma).0).collect());
        has_names(&first.collect::<Vec<_>>())
    }
}

impl Document {
    pub(crate) fn to_fill(&self, fill: &Fill) -> Result<ToFill, OsError> {
        let (sheet, at) = split_sheet(&fill.at);
        let table = self.table(sheet.as_deref().unwrap_or_default())?;
        let (at, words) = (table.part(at)?, Words::of(&table));
        let mut it = match &fill.from {
            Some(from) => {
                dragged(&words, &at, &table.part(split_sheet(from).1)?, &fill.at, from.clone())
            }
            None => {
                let around = block_around(&table, at.rows.start, &table.rows());
                empty_ones(&words, &at, around, sheet.as_deref().unwrap_or_default())?
            }
        };
        it.left = it.rest.len().saturating_sub(MOST_ROWS);
        it.rest.truncate(MOST_ROWS);
        it.examples = different_first(&words, &it);
        Ok(it)
    }

    /// What a model gets to see, and the rows as they are now.
    pub(crate) fn rows_to_fill(
        &self,
        fill: &Fill,
        it: &ToFill,
    ) -> Result<(Value, Vec<AskedRow>), OsError> {
        let sheet = split_sheet(&fill.at).0.unwrap_or_default();
        let table = self.table(&sheet)?;
        let words = Words::of(&table);
        let width = words.rows.iter().map(Vec::len).max().unwrap_or(0);
        let width = it.columns.iter().fold(width, |width, column| width.max(column + 1));
        let shown = |row: usize| {
            let part = Part { rows: row..row + 1, columns: 0..width };
            table.shown(&self.calculated.results, part).next().unwrap_or_default()
        };
        let with_number = |row: &usize, cells: Vec<String>| json!([row + 1, cells]);
        let examples: Vec<Value> =
            it.examples.iter().map(|row| with_number(row, shown(*row))).collect();
        let rest = it.rest.iter().map(|row| {
            let mut cells = shown(*row);
            // What stands there goes away.
            it.columns.iter().filter(|_| fill.from.is_some()).for_each(|at| cells[*at].clear());
            with_number(row, cells)
        });
        let rest: Vec<Value> = rest.collect();
        let letters = |columns: &mut dyn Iterator<Item = usize>| -> Vec<String> {
            columns.map(column_name).collect()
        };
        let mut state = json!({
            "file": fill.path,
            "all_columns": letters(&mut (0..width)),
            "columns": letters(&mut it.columns.iter().copied()),
            "examples": examples,
            "rest": rest,
        });
        if let Some(names) = it.names {
            state["first_row"] = json!(shown(names));
        }
        if !sheet.is_empty() {
            state["sheet"] = json!(sheet);
        }
        let asked = |row: &usize| AskedRow { row: *row, words: words.rows[*row].clone() };
        Ok((state, it.rest.iter().map(asked).collect()))
    }

    /// Whether a row still says the same as when a model was asked about it.
    pub(crate) fn is_as_before(&self, fill: &Fill, asked: &AskedRow) -> bool {
        let sheet = split_sheet(&fill.at).0.unwrap_or_default();
        let Ok(table) = self.table(&sheet) else { return false };
        table.rows().get(asked.row).is_some_and(|row| table.cells(row) == asked.words)
    }

    /// The steps that fill the cells. `cells` can be none, when there was nothing to ask a model.
    pub(crate) fn steps_to_fill(
        &self,
        fill: &Fill,
        cells: &[FilledRow],
    ) -> Result<Vec<Step>, OsError> {
        let it = self.to_fill(fill)?;
        if cells.iter().any(|row| row.text.len() != it.columns.len()) {
            return Err(OsError::Invalid(tr("the table has changed in the meantime").into()));
        }
        let sheet = split_sheet(&fill.at).0.unwrap_or_default();
        let mut work = Work::new(self.lines(), &sheet);
        let before = Words::of(&self.table(&sheet)?);
        for change in &it.changes {
            if let TableChange::Fill { at, from } = change {
                work.fill(at, from)?;
            }
        }
        let new: BTreeMap<usize, &FilledRow> =
            cells.iter().map(|row| (row.row.saturating_sub(1), row)).collect();
        let is_dragged = fill.from.is_some();
        let (at, examples) = (work.find(&fill.at)?, &fill.from);
        let examples = examples.as_ref().map(|from| work.find(from)).transpose()?;
        let has_example = |row| examples.as_ref().is_some_and(|(_, part)| part.rows.contains(&row));
        let separator = work.separator;
        work.rewrite(&at.0, |row, text, _| {
            let mut line = text.to_string();
            for (index, column) in it.columns.iter().enumerate() {
                let old = before.at(row, *column);
                let words = match new.get(&row) {
                    Some(new) if is_dragged => plain_words(&new.text[index]),
                    Some(new) if old.is_empty() => plain_words(&new.text[index]),
                    // Copying made something of it, but nobody knows if that is right.
                    None if is_dragged && at.1.rows.contains(&row) && !has_example(row) => {
                        old.to_string()
                    }
                    _ => continue,
                };
                let is_there =
                    cells_of(&line, separator).get(*column).is_some_and(|it| *it == words);
                // A short row stays short.
                if !is_there && !(words.is_empty() && cells_of(&line, separator).len() <= *column) {
                    line = with_cell(&line, separator, *column, &words);
                }
            }
            Some(line)
        })?;
        Ok(work.steps())
    }
}

/// When there are too many examples, one of each kind counts more than the others.
fn different_first(words: &Words, it: &ToFill) -> Vec<usize> {
    let mut known = BTreeSet::new();
    let is_new = |row: &usize| {
        known.insert(it.columns.iter().map(|at| words.at(*row, *at)).collect::<Vec<_>>())
    };
    let (new, others): (Vec<usize>, Vec<usize>) = it.examples.iter().copied().partition(is_new);
    let mut chosen: Vec<usize> = new.into_iter().chain(others).take(MOST_EXAMPLES).collect();
    chosen.sort_unstable();
    chosen
}

/// The name of cells in a sheet of a book, such as `'My prices'!B2`. A CSV file has no sheets.
pub fn named(sheet: &str, cells: &str) -> String {
    match sheet {
        "" => cells.into(),
        _ if cells.contains('!') => cells.into(),
        _ => format!("'{}'!{cells}", sheet.replace('\'', "''")),
    }
}

/// One line without the signs that stand between cells.
fn plain_words(text: &str) -> String {
    let is_sign = |letter: char| letter.is_control() || letter == BREAK;
    text.replace(is_sign, " ").trim().into()
}

#[cfg(test)]
#[path = "by_example_tests.rs"]
mod tests;

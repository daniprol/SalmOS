//! Which cells of a [`Fill`](os_core::Fill) plain code can do, such as formulas and lists, and which are for a model.

use std::collections::BTreeSet;
use std::ops::Range;

use os_core::document::Block;
use os_core::{OsError, TableChange, tr};

use super::by_example::{ToFill, Words, named};
use super::filling::counts_on;
use super::reading::Part;

/// From so many numbers on, they count on also when nobody dragged them.
const LEAST_NUMBERS: usize = 3;

/// The corner of a selection was dragged over other cells. All columns are copied as always, and those with
/// different words in them are for a model.
pub(super) fn dragged(
    words: &Words,
    at: &Part,
    from: &Part,
    name: &str,
    from_name: String,
) -> ToFill {
    let changes = vec![TableChange::Fill { at: name.into(), from: from_name }];
    let rest: Vec<usize> = at.rows.clone().filter(|row| !from.rows.contains(row)).collect();
    let goes_down = at.columns == from.columns;
    let rest: Vec<usize> =
        rest.into_iter().filter(|row| goes_down && words.has_others(*row, &at.columns)).collect();
    if rest.is_empty() {
        return ToFill { changes, ..ToFill::default() };
    }
    let needs_model = |column: &usize| {
        let cells: BTreeSet<&str> = from.rows.clone().map(|row| words.at(row, *column)).collect();
        cells.len() > 1 && !cells.iter().all(|it| it.starts_with('=') || words.is_number(it))
    };
    let columns: Vec<usize> = at.columns.clone().filter(needs_model).collect();
    let names = from.rows.start.checked_sub(1);
    ToFill { changes, columns, names, examples: from.rows.clone().collect(), rest, left: 0 }
}

/// The empty cells in some columns. `around` are the rows of the table that the first cell is in.
pub(super) fn empty_ones(
    words: &Words,
    at: &Part,
    around: Range<usize>,
    sheet: &str,
) -> Result<ToFill, OsError> {
    let end = at.rows.end.min(words.rows.len());
    let rows = if at.rows.len() > 1 { at.rows.start.min(end)..end } else { around.clone() };
    let around = around.start.min(rows.start)..around.end.max(rows.end);
    let names = words.may_be_names(around.clone()).then_some(around.start);
    let is_usual = |row: &usize| Some(*row) != names;
    let mut it = ToFill { names, ..ToFill::default() };
    let (mut rest, mut has_empty) = (BTreeSet::new(), false);
    for column in at.columns.clone() {
        let is_empty = |row: &usize| words.at(*row, column).trim().is_empty();
        let empty: Vec<usize> = rows
            .clone()
            .filter(is_usual)
            .filter(|row| is_empty(row) && words.has_others(*row, &at.columns))
            .collect();
        if empty.is_empty() {
            continue;
        }
        has_empty = true;
        let filled: Vec<usize> =
            around.clone().filter(is_usual).filter(|row| !is_empty(row)).collect();
        if filled.is_empty() && names.is_none_or(|row| is_empty(&row)) {
            let text =
                tr("write the first one or two by hand, and then the rest can be filled like them");
            return Err(OsError::File(text.into()));
        }
        match without_model(words, column, &filled, &empty, sheet) {
            Some(changes) => it.changes.extend(changes),
            None => {
                it.columns.push(column);
                rest.extend(empty);
            }
        }
    }
    if !has_empty {
        let text = tr("there is no empty cell to fill in this column");
        return Err(OsError::File(text.into()));
    }
    let is_filled = |row: &usize| it.columns.iter().all(|at| !words.at(*row, *at).is_empty());
    it.examples = around.filter(is_usual).filter(is_filled).collect();
    it.rest = rest.into_iter().collect();
    Ok(it)
}

/// Formulas are copied from the row next to them, and numbers count on when they come right after others.
fn without_model(
    words: &Words,
    column: usize,
    filled: &[usize],
    empty: &[usize],
    sheet: &str,
) -> Option<Vec<TableChange>> {
    let name = |rows: Range<usize>| {
        let block = Block { top: rows.start, bottom: rows.end - 1, left: column, right: column };
        named(sheet, &block.name())
    };
    let (first, last) = (*filled.first()?, *filled.last()?);
    if filled.iter().all(|row| words.at(*row, column).starts_with('=')) {
        let from_nearest = |run: Range<usize>| {
            let above = filled.iter().rfind(|row| **row < run.start);
            let from = *above.or(filled.iter().find(|row| **row > run.start))?;
            let at = name(run.start.min(from)..run.end.max(from + 1));
            Some(TableChange::Fill { at, from: name(from..from + 1) })
        };
        return runs(empty).into_iter().map(from_nearest).collect();
    }
    let numbers: Vec<&str> = filled.iter().map(|row| words.at(*row, column)).collect();
    let is_list = numbers.len() >= LEAST_NUMBERS
        && last - first + 1 == filled.len()
        && empty.first() == Some(&(last + 1))
        && runs(empty).len() == 1
        && counts_on(&numbers, words.has_comma);
    let at = first..last + 1 + empty.len();
    is_list.then(|| vec![TableChange::Fill { at: name(at), from: name(first..last + 1) }])
}

/// Rows that follow each other.
fn runs(rows: &[usize]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for row in rows {
        match runs.last_mut().filter(|run| run.end == *row) {
            Some(run) => run.end += 1,
            None => runs.push(*row..row + 1),
        }
    }
    runs
}

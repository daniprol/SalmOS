//! Makes the steps for what somebody wants from a table, see [`TableChange`]. A row that comes or goes also changes
//! the formulas that are about cells below it, and all of that is one change for undo.

use std::ops::Range;

use os_core::document::cells::{cells_of, with_cell, with_new_cells, without_cells};
use os_core::document::results::Results;
use os_core::document::{Named, Rows, lines_of, text_of};
use os_core::{Line, OsError, Selection, Spot, Step, TableChange};
use os_xlsx::{Axis, Change, Shift, formula_after};

use super::reading::{Part, Table};

/// A CSV file has one sheet. Its formulas never name it.
const SHEET: &str = "";

/// The steps that do these changes, one after the other. `results` are those of the lines, for sorting.
pub fn steps_for(
    lines: &[Line],
    separator: char,
    results: &Results,
    changes: &[TableChange],
) -> Result<Vec<Step>, OsError> {
    let mut work = Work { lines: lines.to_vec(), separator, steps: Vec::new() };
    for change in changes {
        match change {
            TableChange::Put { at, text } => work.put(at, text)?,
            TableChange::Insert { at } => work.shift(at, false)?,
            TableChange::Remove { at } => work.shift(at, true)?,
            TableChange::Fill { at, from } => work.fill(at, from)?,
            TableChange::Sort { by, at, down } => {
                // They are only right for the lines that they were made for.
                let results = if work.steps.is_empty() { &results[..] } else { &[] };
                work.sort(by, at.as_deref(), *down, results)?;
            }
        }
    }
    Ok(work.steps)
}

/// A copy of the table, and the steps that changed it.
pub(super) struct Work {
    pub lines: Vec<Line>,
    pub separator: char,
    steps: Vec<Step>,
}

impl Work {
    /// The table as it is now.
    pub fn table(&self) -> Table<'_> {
        Table { lines: &self.lines, separator: self.separator }
    }

    pub fn do_step(&mut self, step: Step) -> Result<(), OsError> {
        let Step::Lines { old, new, .. } = &step;
        if old != new {
            step.apply(&mut self.lines)?;
            self.steps.push(step);
        }
        Ok(())
    }

    fn put(&mut self, at: &str, text: &str) -> Result<(), OsError> {
        let Part { rows, columns } = self.table().part(at)?;
        let lines = self.table().rows();
        // An empty line for each row below the last one.
        let line = |row: usize| {
            lines.get(row).map_or(self.lines.len() + row.saturating_sub(lines.len()), |it| it.start)
        };
        let from = Spot { line: line(rows.start), letter: columns.start };
        let to = Spot { line: line(rows.end - 1), letter: columns.end - 1 };
        let (total, separator) = (self.lines.len(), self.separator);
        let all = Rows { lines: &self.lines, first: 0, total, separator };
        match all.put(Selection { from, to }, text) {
            Some((step, _)) => self.do_step(step),
            None => Ok(()),
        }
    }

    fn shift(&mut self, at: &str, removes: bool) -> Result<(), OsError> {
        let named = Named::parse(at);
        let part = self.table().part(at)?;
        let (axis, range) = match named {
            Some(Named { rows: Some(_), columns: None }) => (Axis::Rows, part.rows),
            Some(Named { rows: None, columns: Some(_) }) => (Axis::Columns, part.columns),
            _ => {
                let words =
                    "`at` has to name whole rows such as `3:4`, or whole columns such as `B:C`";
                return Err(OsError::Invalid(words.into()));
            }
        };
        match axis {
            Axis::Rows => self.shift_rows(range.clone(), removes)?,
            Axis::Columns => self.rewrite(|_, row, separator| {
                (!row.is_empty()).then(|| match removes {
                    true => without_cells(row, separator, range.clone()),
                    false => with_new_cells(row, separator, range.start, range.len()),
                })
            })?,
        }
        let number = |place: usize| u32::try_from(place).unwrap_or(u32::MAX);
        let shift = Shift { axis, at: number(range.start), count: number(range.len()), removes };
        let change = Change::Shift { sheet: SHEET.into(), shift };
        self.rewrite_formulas(|formula, _, _| formula_after(formula, SHEET, &change))
    }

    fn shift_rows(&mut self, range: Range<usize>, removes: bool) -> Result<(), OsError> {
        let rows = self.table().rows();
        let Some(first) = rows.get(range.start) else { return Ok(()) };
        let at = first.start;
        if !removes {
            // As empty as Excel writes them, because many programs leave out a line with nothing in it.
            let signs = self.separator.to_string().repeat(self.table().width(&rows) - 1);
            let new = vec![Line::from(&*signs); range.len()];
            return self.do_step(Step::Lines { at, old: Vec::new(), new });
        }
        let end = rows.get(range.end - 1).map_or(self.lines.len(), |row| row.end);
        let old = self.lines[at..end].to_vec();
        let new = if old.len() == self.lines.len() { vec![Line::default()] } else { Vec::new() };
        self.do_step(Step::Lines { at, old, new })
    }

    /// Writes rows again. `write` gets the number of a row, its text and the separator, and gives the new text if
    /// it is another one. Rows that are next to each other become one step.
    pub fn rewrite(
        &mut self,
        mut write: impl FnMut(usize, &str, char) -> Option<String>,
    ) -> Result<(), OsError> {
        let mut steps: Vec<(Range<usize>, Vec<Line>)> = Vec::new();
        for (index, row) in self.table().rows().into_iter().enumerate() {
            let text = text_of(&self.lines[row.clone()]);
            let new = write(index, &text, self.separator).filter(|new| *new != text);
            let Some(new) = new else { continue };
            match steps.last_mut().filter(|(range, _)| range.end == row.start) {
                Some((range, lines)) => {
                    range.end = row.end;
                    lines.extend(lines_of(&new));
                }
                None => steps.push((row, lines_of(&new))),
            }
        }
        // From below, so that those above stay where they are.
        for (range, new) in steps.into_iter().rev() {
            let old = self.lines[range.clone()].to_vec();
            self.do_step(Step::Lines { at: range.start, old, new })?;
        }
        Ok(())
    }

    /// Writes formulas again. `write` gets one without `=`, with its row and its column.
    fn rewrite_formulas(
        &mut self,
        mut write: impl FnMut(&str, usize, usize) -> Option<String>,
    ) -> Result<(), OsError> {
        self.rewrite(|index, row, separator| {
            if !row.contains('=') {
                return None;
            }
            let mut new = row.to_string();
            for (column, cell) in cells_of(row, separator).iter().enumerate() {
                let formula = cell.strip_prefix('=').and_then(|it| write(it, index, column));
                if let Some(formula) = formula {
                    new = with_cell(&new, separator, column, &format!("={formula}"));
                }
            }
            Some(new)
        })
    }
}

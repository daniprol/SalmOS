//! Makes the steps for what somebody wants from a table, see [`TableChange`]. A row that comes or goes also changes
//! the formulas that are about cells below it, and all of that is one change for undo.

use std::ops::Range;

use os_core::document::cells::{cells_of, with_cell};
use os_core::document::looks::CellMark;
use os_core::document::results::Results;
use os_core::document::sheets::{Sheet, separator_in, sheets_of, split_sheet};
use os_core::document::{Rows, rewritten, text_of};
use os_core::{Line, LineKind, OsError, Selection, Spot, Step, TableChange, tr};

use super::reading::{Part, Table, sheet_in};
use super::styling::check_large_cells;

/// The steps that do these changes, one after the other. Names of cells without a sheet are about `home`. `results` are
/// those of the lines, for sorting.
pub fn steps_for(
    lines: &[Line],
    home: &str,
    results: &Results,
    changes: &[TableChange],
) -> Result<Vec<Step>, OsError> {
    let mut work = Work::new(lines, home);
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
            _ if !work.is_book() => {
                let text = tr("a CSV file has no looks and no sheets. An Excel file has them");
                return Err(OsError::Invalid(text.into()));
            }
            TableChange::Look { at, look, on } => work.look(at, look, *on)?,
            TableChange::Width { at, letters } => work.width(at, *letters)?,
            TableChange::Merge { at } => work.merge(at, true)?,
            TableChange::Unmerge { at } => work.merge(at, false)?,
            TableChange::AddSheet { name } => {
                work.add_sheet(name)?;
                // Whoever makes a sheet fills it next. Otherwise its first cells would overwrite the sheet that shows.
                work.home = name.clone();
            }
            TableChange::RenameSheet { sheet, name } => work.rename_sheet(sheet, name)?,
            TableChange::RemoveSheet { sheet } => work.remove_sheet(sheet)?,
        }
    }
    Ok(work.steps)
}

/// A copy of the document, and the steps that changed it.
pub(super) struct Work {
    pub lines: Vec<Line>,
    pub separator: char,
    pub home: String,
    steps: Vec<Step>,
}

impl Work {
    pub fn new(lines: &[Line], home: &str) -> Self {
        let (separator, steps) = (separator_in(lines), Vec::new());
        Work { lines: lines.to_vec(), separator, home: home.into(), steps }
    }

    /// What it took to come here, one step after the other.
    pub fn steps(self) -> Vec<Step> {
        self.steps
    }

    fn is_book(&self) -> bool {
        self.lines.first().is_some_and(|line| line.kind != LineKind::Plain)
    }

    /// The cells that a name is about, and their sheet.
    pub fn find(&self, name: &str) -> Result<(Sheet, Part), OsError> {
        let (sheet, cells) = split_sheet(name);
        let sheet = sheet_in(&self.lines, sheet.as_ref().unwrap_or(&self.home))?;
        let part = self.table(&sheet).part(cells)?;
        Ok((sheet, part))
    }

    /// The rows of a sheet as they are now.
    pub fn table(&self, sheet: &Sheet) -> Table<'_> {
        Table::of(&self.lines, sheet)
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
        let (sheet, Part { rows, columns }) = self.find(at)?;
        let table = self.table(&sheet);
        let lines = table.rows();
        // An empty line for each row below the last one.
        let line = |row: usize| {
            let below = table.lines.len() + row.saturating_sub(lines.len());
            lines.get(row).map_or(below, |it| it.start)
        };
        let from = Spot { line: line(rows.start), letter: columns.start };
        let to = Spot { line: line(rows.end - 1), letter: columns.end - 1 };
        let all = Rows {
            lines: table.lines,
            first: 0,
            total: table.lines.len(),
            separator: self.separator,
        };
        match all.put(Selection { from, to }, text) {
            Some((step, _)) => {
                check_large_cells(table.lines, &step)?;
                self.do_step(step.moved_by(sheet.rows.start))
            }
            None => Ok(()),
        }
    }

    /// An empty row, with as many cells as the others in a CSV file. Many programs leave out a line with nothing in it.
    pub fn empty_row(&self, sheet: &Sheet) -> Line {
        if self.is_book() {
            return Line { kind: LineKind::Row, ..Line::default() };
        }
        let table = self.table(sheet);
        Line::from(&*self.separator.to_string().repeat(table.width(&table.rows()) - 1))
    }

    /// Makes empty rows at the end of a sheet, until there are so many. Returns where it is then.
    pub fn make_room(&mut self, sheet: &Sheet, count: usize) -> Result<Sheet, OsError> {
        let missing = count.saturating_sub(self.table(sheet).rows().len());
        let kind = if self.is_book() { LineKind::Row } else { LineKind::Plain };
        let new = vec![Line { kind, ..Line::default() }; missing];
        self.do_step(Step::Lines { at: sheet.rows.end, old: Vec::new(), new })?;
        Ok(Sheet { rows: sheet.rows.start..sheet.rows.end + missing, ..sheet.clone() })
    }

    /// Writes rows again. `write` gets the number of a row, its text and what its cells look like, which it can change.
    /// It gives the new text if it is another one. Rows that are next to each other become one step.
    pub fn rewrite(
        &mut self,
        sheet: &Sheet,
        mut write: impl FnMut(usize, &str, &mut Vec<CellMark>) -> Option<String>,
    ) -> Result<(), OsError> {
        let mut steps: Vec<(Range<usize>, Vec<Line>)> = Vec::new();
        for (index, row) in self.table(sheet).rows().into_iter().enumerate() {
            let row = sheet.rows.start + row.start..sheet.rows.start + row.end;
            let old = &self.lines[row.clone()];
            let text = text_of(old);
            let mut looks = old[0].cells.clone();
            let new = write(index, &text, &mut looks).filter(|new| *new != text);
            if new.is_none() && looks == old[0].cells {
                continue;
            }
            let mut new = rewritten(old, new.as_ref().unwrap_or(&text));
            new[0].cells = looks;
            match steps.last_mut().filter(|(range, _)| range.end == row.start) {
                Some((range, lines)) => {
                    range.end = row.end;
                    lines.extend(new);
                }
                None => steps.push((row, new)),
            }
        }
        // From below, so that those above stay where they are.
        for (range, new) in steps.into_iter().rev() {
            let old = self.lines[range.clone()].to_vec();
            self.do_step(Step::Lines { at: range.start, old, new })?;
        }
        Ok(())
    }

    /// Changes one line without rows, such as the title of a sheet.
    pub fn change_line(
        &mut self,
        at: usize,
        change: impl FnOnce(&mut Line),
    ) -> Result<(), OsError> {
        let old = self.lines[at].clone();
        let mut new = old.clone();
        change(&mut new);
        self.do_step(Step::Lines { at, old: vec![old], new: vec![new] })
    }

    /// Writes formulas again, those in all sheets and those behind names. `write` gets one without `=` and the name of
    /// its sheet.
    pub fn rewrite_formulas(
        &mut self,
        write: impl Fn(&str, &str) -> Option<String>,
    ) -> Result<(), OsError> {
        let separator = self.separator;
        let new_row = |row: &str, home: &str| {
            if !row.contains('=') {
                return None;
            }
            let mut new = row.to_string();
            for (column, cell) in cells_of(row, separator).iter().enumerate() {
                if let Some(formula) = cell.strip_prefix('=').and_then(|it| write(it, home)) {
                    new = with_cell(&new, separator, column, &format!("={formula}"));
                }
            }
            Some(new)
        };
        for sheet in sheets_of(&self.lines) {
            let home = sheet.name(&self.lines).to_string();
            self.rewrite(&sheet, |_, row, _| new_row(row, &home))?;
        }
        for at in 0..self.lines.len() {
            if self.lines[at].kind != LineKind::Name {
                break;
            }
            let new = new_row(&self.lines[at].text, "");
            self.change_line(at, |line| line.text = new.unwrap_or_else(|| line.text.clone()))?;
        }
        Ok(())
    }
}

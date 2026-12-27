//! What cells look like, how wide columns are, large cells made of several, and the names of sheets. Only for books.

use os_core::document::cells::{CELL, cells_of, with_cell};
use os_core::document::large::written_behind;
use os_core::document::looks::{CellLook, set_look};
use os_core::document::sheets::{Sheet, sheet_named, sheets_of};
use os_core::{Line, LineKind, OsError, Step, tr, tr_with};
use os_xlsx::{Area, Change, Place, formula_after, is_good_name, quoted, same_sheet};

use super::changes::Work;
use super::is_hidden;
use super::reading::{Part, sheet_in};

/// The part of the line for a name that says which sheet it belongs to.
const HOME: usize = 2;
/// As wide as Excel allows.
const WIDEST: u32 = 255;

/// Fails when a step would write behind a large cell. `lines` are those of the sheet.
pub fn check_large_cells(lines: &[Line], step: &Step) -> Result<(), OsError> {
    let is_book = lines.first().is_some_and(|line| line.kind == LineKind::Row);
    match written_behind(lines, 0, step, CELL).filter(|_| is_book) {
        None => Ok(()),
        Some(large) => {
            let text = tr_with(
                "only the first cell of {cells} can have something, because they are one",
                &[("cells", &large.name())],
            );
            Err(OsError::Invalid(text))
        }
    }
}

impl Work {
    pub(super) fn look(&mut self, at: &str, look: &CellLook, on: bool) -> Result<(), OsError> {
        if !look.is_style() {
            return Err(OsError::Invalid("this is no look for cells".into()));
        }
        let (sheet, Part { rows, columns }) = self.find(at)?;
        let sheet = self.make_room(&sheet, rows.end)?;
        self.rewrite(&sheet, |row, _, looks| {
            if rows.contains(&row) {
                set_look(looks, columns.clone(), look, on);
            }
            None
        })
    }

    pub(super) fn width(&mut self, at: &str, letters: u32) -> Result<(), OsError> {
        let (sheet, Part { columns, .. }) = self.find(at)?;
        let Some(title) = sheet.title else { return Ok(()) };
        let look = CellLook::Width(letters.clamp(1, WIDEST));
        self.change_line(title, |line| set_look(&mut line.cells, columns, &look, true))
    }

    /// Merges cells, or takes all large ones apart that are in `at`.
    pub(super) fn merge(&mut self, at: &str, merges: bool) -> Result<(), OsError> {
        let (sheet, Part { rows, columns }) = self.find(at)?;
        let place = |row: usize, column: usize| Place::new(row as u32, column as u32);
        let area =
            Area::new(place(rows.start, columns.start), place(rows.end - 1, columns.end - 1));
        let sheet = if merges { self.make_room(&sheet, rows.end)? } else { sheet };
        // Two large cells can't share a cell.
        let mut merged = self.merged_in(&sheet);
        merged.retain(|other| !other.touches(&area));
        if merges {
            merged.push(area);
            let separator = self.separator;
            self.rewrite(&sheet, |row, text, _| {
                if !rows.contains(&row) {
                    return None;
                }
                let cells = cells_of(text, separator);
                let is_lost = |column: &usize| {
                    (row, *column) != (rows.start, columns.start)
                        && cells.get(*column).is_some_and(|cell| !cell.is_empty())
                };
                let lost = columns.clone().filter(is_lost);
                Some(lost.fold(text.into(), |text: String, column| {
                    with_cell(&text, separator, column, "")
                }))
            })?;
        }
        self.set_merged(&sheet, &merged)
    }

    pub(super) fn add_sheet(&mut self, name: &str) -> Result<(), OsError> {
        self.check_name(name, None)?;
        let new = [(LineKind::Sheet, name), (LineKind::Row, "")];
        let new = new.map(|(kind, text)| Line { kind, ..Line::from(text) });
        self.do_step(Step::Lines { at: self.lines.len(), old: Vec::new(), new: new.into() })
    }

    pub(super) fn rename_sheet(&mut self, sheet: &str, name: &str) -> Result<(), OsError> {
        let from = sheet_in(&self.lines, sheet)?;
        self.check_name(name, from.title)?;
        let Some(title) = from.title else { return Ok(()) };
        let old = self.lines[title].text.clone();
        let change = Change::Rename { from: old.clone(), to: name.into() };
        self.rewrite_formulas(|formula, home| formula_after(formula, home, &change))?;
        self.change_line(title, |line| line.text = name.into())?;
        // Some names and charts belong to this sheet.
        for at in 0..self.lines.len() {
            let line = &self.lines[at];
            if line.kind != LineKind::Name {
                break;
            }
            if cells_of(&line.text, CELL).get(HOME).is_some_and(|home| same_sheet(home, &old)) {
                let text = with_cell(&line.text, CELL, HOME, name);
                self.change_line(at, |line| line.text = text)?;
            }
        }
        if self.home.to_lowercase() == old.to_lowercase() {
            self.home = name.into();
        }
        Ok(())
    }

    pub(super) fn remove_sheet(&mut self, sheet: &str) -> Result<(), OsError> {
        let gone = sheet_in(&self.lines, sheet)?;
        let is_seen = |other: &Sheet| *other != gone && !is_hidden(&self.lines, other);
        if !sheets_of(&self.lines).iter().any(is_seen) {
            return Err(OsError::Invalid(tr("a file needs a sheet that isn't hidden").into()));
        }
        let Some(title) = gone.title else { return Ok(()) };
        let name = self.lines[title].text.clone();
        let old = self.lines[title..gone.rows.end].to_vec();
        self.do_step(Step::Lines { at: title, old, new: Vec::new() })?;
        // The tables on it have names for their cells, and other names are only for this sheet.
        let start = format!("={}!", quoted(&name));
        let names = self.lines.iter().take_while(|line| line.kind == LineKind::Name);
        let names: Vec<Vec<String>> = names.map(|line| cells_of(&line.text, CELL)).collect();
        let is_here = |name: &&Vec<String>| name.get(1).is_some_and(|it| it.starts_with(&start));
        let table = |name: &Vec<String>| Some(name.first()?.strip_suffix("[#All]")?.to_string());
        let tables: Vec<String> = names.iter().filter(is_here).filter_map(table).collect();
        for (at, cells) in names.iter().enumerate().rev() {
            let table = cells[0].split('[').next().unwrap_or_default();
            let is_table = tables.iter().any(|other| other == table);
            if is_table || cells.get(HOME).is_some_and(|home| same_sheet(home, &name)) {
                let old = vec![self.lines[at].clone()];
                self.do_step(Step::Lines { at, old, new: Vec::new() })?;
            }
        }
        let change = Change::Remove { sheet: name.clone(), tables };
        self.rewrite_formulas(|formula, home| formula_after(formula, home, &change))?;
        if same_sheet(&self.home, &name) {
            self.home.clear();
        }
        Ok(())
    }

    /// `of` is the title of the sheet that gets the name.
    fn check_name(&self, name: &str, of: Option<usize>) -> Result<(), OsError> {
        if !is_good_name(name) {
            let text = tr_with("a sheet can't be called “{name}”", &[("name", &name)]);
            return Err(OsError::Invalid(text));
        }
        let taken = sheet_named(&self.lines, Some(name)).filter(|sheet| sheet.title != of);
        match taken {
            Some(_) => {
                Err(OsError::Invalid(tr("There is already something with this name").into()))
            }
            None => Ok(()),
        }
    }
}

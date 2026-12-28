//! Rows and columns that come and go. Formulas in all sheets follow, and what cells look like goes along with them.

use os_core::document::Named;
use os_core::document::cells::{with_new_cells, without_cells};
use os_core::document::looks::{CellLook, CellMark, insert_cells, remove_cells};
use os_core::document::sheets::{Sheet, split_sheet};
use os_core::{Line, OsError, Step};
use os_xlsx::{Area, Axis, Change, Place, Shift, formula_after};

use super::changes::Work;

impl Work {
    pub(super) fn shift(&mut self, at: &str, removes: bool) -> Result<(), OsError> {
        let (mut sheet, part) = self.find(at)?;
        let (axis, range) = match Named::parse(split_sheet(at).1) {
            Some(Named { rows: Some(_), columns: None }) => (Axis::Rows, part.rows),
            Some(Named { rows: None, columns: Some(_) }) => (Axis::Columns, part.columns),
            _ => {
                let words =
                    "`at` has to name whole rows such as `3:4`, or whole columns such as `B:C`";
                return Err(OsError::Invalid(words.into()));
            }
        };
        let number = |place: usize| u32::try_from(place).unwrap_or(u32::MAX);
        let shift = Shift { axis, at: number(range.start), count: number(range.len()), removes };
        let merged = self.merged_in(&sheet);
        let separator = self.separator;
        match axis {
            Axis::Rows => sheet = self.shift_rows(&sheet, &shift)?,
            Axis::Columns => {
                let shift_looks = |looks: &mut Vec<CellMark>| {
                    if removes {
                        remove_cells(looks, range.clone())
                    } else {
                        insert_cells(looks, range.start, range.len())
                    }
                };
                if let Some(title) = sheet.title {
                    self.change_line(title, |line| shift_looks(&mut line.cells))?;
                }
                self.rewrite(&sheet, |_, row, looks| {
                    shift_looks(looks);
                    (!row.is_empty()).then(|| {
                        if removes {
                            without_cells(row, separator, range.clone())
                        } else {
                            with_new_cells(row, separator, range.start, range.len())
                        }
                    })
                })?
            }
        }
        if !merged.is_empty() {
            let merged: Vec<Area> = merged.into_iter().filter_map(|it| shift.area(it)).collect();
            self.set_merged(&sheet, &merged)?;
        }
        let name = sheet.name(&self.lines).to_string();
        let change = Change::Shift { sheet: name, shift };
        self.rewrite_formulas(|formula, home| formula_after(formula, home, &change))
    }

    /// Returns where the sheet is then.
    fn shift_rows(&mut self, sheet: &Sheet, shift: &Shift) -> Result<Sheet, OsError> {
        let table = self.table(sheet);
        let rows = table.rows();
        let (from, count) = (shift.at as usize, shift.count as usize);
        let Some(first) = rows.get(from) else { return Ok(sheet.clone()) };
        let at = sheet.rows.start + first.start;
        let (old, new) = if shift.removes {
            let end = rows.get(from + count - 1).map_or(table.lines.len(), |row| row.end);
            let old = table.lines[first.start..end].to_vec();
            // There is always one row.
            let is_all = old.len() == table.lines.len();
            let kind = old[0].kind;
            (old, vec![Line { kind, ..Line::default() }; usize::from(is_all)])
        } else {
            // New rows look like the one above them.
            let above = from.checked_sub(1).and_then(|above| table.lines.get(rows[above].start));
            let mut looks = above.map(|above| above.cells.clone()).unwrap_or_default();
            looks.retain(|mark| !matches!(mark.look, CellLook::Comment(_)));
            let empty = Line { cells: looks, ..self.empty_row(sheet) };
            (Vec::new(), vec![empty; count])
        };
        let end = sheet.rows.end - old.len() + new.len();
        self.do_step(Step::Lines { at, old, new })?;
        Ok(Sheet { rows: sheet.rows.start..end, ..sheet.clone() })
    }

    /// The cells that are one large cell.
    pub(super) fn merged_in(&self, sheet: &Sheet) -> Vec<Area> {
        let mut areas = Vec::new();
        for (row, line) in (0..).zip(self.table(sheet).lines) {
            for mark in &line.cells {
                if let CellLook::Merged(rows) = mark.look {
                    let first = Place::new(row, mark.from as u32);
                    let last = Place::new(row + rows.max(1) as u32 - 1, mark.to as u32 - 1);
                    areas.push(Area::new(first, last));
                }
            }
        }
        areas
    }

    /// Makes these the only large cells of a sheet.
    pub(super) fn set_merged(&mut self, sheet: &Sheet, areas: &[Area]) -> Result<(), OsError> {
        self.rewrite(sheet, |row, _, looks| {
            looks.retain(|mark| !matches!(mark.look, CellLook::Merged(_)));
            for area in areas.iter().filter(|area| area.first.row as usize == row) {
                let rows = (area.last.row - area.first.row + 1) as usize;
                if area.first != area.last {
                    let (from, to) = (area.first.column as usize, area.last.column as usize + 1);
                    looks.push(CellMark { from, to, look: CellLook::Merged(rows) });
                }
            }
            os_core::document::looks::tidy(looks);
            None
        })
    }
}

//! Takes everything along when rows or columns come and go, or a sheet has a new name or is gone. References are in many
//! parts: in cells, rules, names, tables, comments, drawings, charts and pivot tables.
//!
//! - this file: looks first whether all of it can be done, then goes through the parts.
//! - [`rules`]: where the parts have references. Everything that is known about it is in this one list.
//! - [`walk`]: goes through a part and changes what the rules name.
//! - [`value`]: changes one formula or area.
//! - [`drawings`]: pictures, charts and buttons, which hang on cells.

mod drawings;
mod rules;
mod value;
mod walk;

use crate::book::Book;
use crate::place::{Area, Place, Shift};
use crate::reference::same_sheet;
use crate::{Refused, Whole, cell, shared, tables, xml};

pub use value::formula_after;

/// What formulas have to follow.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// Rows or columns come or go.
    Shift {
        sheet: String,
        shift: Shift,
    },
    Rename {
        from: String,
        to: String,
    },
    /// A sheet is gone, with the tables on it.
    Remove {
        sheet: String,
        tables: Vec<String>,
    },
}

pub fn apply(book: &mut Book, change: &Change) -> Result<(), Refused> {
    let mut on_sheet = Vec::new();
    let mut old_tables = Vec::new();
    if let Change::Shift { sheet, shift } = change {
        let sheet = book.sheet(sheet)?;
        check(book, &sheet, shift)?;
        old_tables = tables::all(book, &sheet)?;
        tables::check(book, &old_tables, shift)?;
        on_sheet = book.used_by(&sheet.part)?.into_iter().filter_map(|part| part.part).collect();
        on_sheet.push(sheet.part);
    }
    for sheet in book.sheets.clone() {
        // A cell that says "the same formula as there" is wrong when only one of them moves.
        let xml = book.package.read(&sheet.part)?;
        if xml.contains("\"shared\"") {
            book.package.write(&sheet.part, shared::unshare(&xml)?)?;
        }
        let mut parts = vec![sheet.part.clone()];
        parts.extend(book.used_by(&sheet.part)?.into_iter().filter_map(|part| part.part));
        // Pictures have nothing that moves.
        let is_xml = |part: &String| part.ends_with(".xml") || part.ends_with(".vml");
        for part in parts.into_iter().filter(is_xml) {
            if !book.package.has(&part) {
                continue;
            }
            // A part of two sheets can't move with one of them.
            if on_sheet.contains(&part) && !is_about(change, &sheet.name) {
                return Err(Refused::Unknown(part));
            }
            move_part(book, &part, Some(&sheet.name), change)?;
        }
    }
    let caches = book.package.names().into_iter();
    let caches = caches.filter(|name| name.starts_with("xl/pivotcache/pivotcachedefinition"));
    for part in caches.chain([book.workbook.clone()]) {
        move_part(book, &part, None, change)?;
    }
    if let Change::Shift { sheet, shift } = change {
        let sheet = book.sheet(sheet)?;
        tables::change_columns(book, &sheet, &old_tables, shift)?;
    }
    book.forget_calculation_order()
}

fn is_about(change: &Change, name: &str) -> bool {
    match change {
        Change::Shift { sheet, .. } | Change::Remove { sheet, .. } => same_sheet(sheet, name),
        Change::Rename { from, .. } => same_sheet(from, name),
    }
}

/// `home` is the sheet that the part belongs to.
fn move_part(
    book: &mut Book,
    part: &str,
    home: Option<&str>,
    change: &Change,
) -> Result<(), Refused> {
    let old = book.package.read(part)?;
    let new = walk::walk(&old, home, change)?;
    if new != old {
        book.package.write(part, new)?;
    }
    Ok(())
}

/// Refuses a change that goes through something which only stays whole.
fn check(book: &mut Book, sheet: &crate::book::Sheet, shift: &Shift) -> Result<(), Refused> {
    let end = shift.at.checked_add(shift.count).filter(|end| *end <= shift.axis.length());
    if shift.count == 0 || end.is_none() {
        return Err(Refused::NoRoom);
    }
    let xml = book.package.read(&sheet.part)?;
    if shared::filled_areas(&xml)?.into_iter().any(|area| shift.cuts(area)) {
        return Err(Refused::Cuts(Whole::Array));
    }
    let mut falls_off = false;
    cell::each(&xml, |cell| {
        let is_full = cell.value.is_some() || cell.formula.is_some() || !cell.inner.is_empty();
        falls_off |= !shift.removes && is_full && shift.place(cell.at).is_none();
        Ok(())
    })?;
    if falls_off {
        return Err(Refused::NoRoom);
    }
    for filter in xml::find_all(&xml, "autoFilter")? {
        let area = filter.tag.get("ref").and_then(Area::parse);
        let has_header = |area: Area| shift.place(area.first).is_some();
        // A filter counts its columns from its first one.
        let is_cut = |area: Area| {
            matches!(shift.axis, crate::Axis::Columns)
                && !filter.inner.is_empty()
                && shift.cuts(area)
        };
        if area.is_none_or(|area| !has_header(area) || is_cut(area)) {
            return Err(Refused::Cuts(Whole::Filter));
        }
    }
    for relation in crate::book::relations(&mut book.package, &sheet.part)? {
        let (Some(part), "pivotTable") = (relation.part, relation.kind.as_str()) else { continue };
        for location in xml::find_all(&book.package.read(&part)?, "location")? {
            let area = location.tag.get("ref").and_then(Area::parse);
            if area.is_none_or(|area| shift.cuts(area)) {
                return Err(Refused::Cuts(Whole::Pivot));
            }
        }
    }
    Ok(())
}

/// The new place of a cell that was at `at` on `sheet`, and the new name of the sheet. `None` when it is gone.
pub fn follow(change: &Change, sheet: &str, at: Place) -> Option<(String, Place)> {
    match change {
        Change::Shift { shift, .. } if is_about(change, sheet) => {
            Some((sheet.into(), shift.place(at)?))
        }
        Change::Rename { to, .. } if is_about(change, sheet) => Some((to.clone(), at)),
        Change::Remove { .. } if is_about(change, sheet) => None,
        _ => Some((sheet.into(), at)),
    }
}

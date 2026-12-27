//! The tables of a sheet: areas with a name, whose first row has the names of the columns. These names are also in
//! the part of the table, and Excel calls a file broken when the two differ.

use std::collections::BTreeMap;

use crate::book::{Book, Sheet, relations};
use crate::cells::{CellEdit, New};
use crate::package::broken;
use crate::place::{Area, Axis, Place, Shift};
use crate::xml::{self, Tag, find_all};
use crate::{Content, Refused, Whole};

pub struct Table {
    part: String,
    /// As formulas have it.
    pub name: String,
    pub area: Area,
    /// 0 or 1, as for `totals`.
    pub headers: u32,
    pub totals: u32,
    pub columns: Vec<String>,
}

pub fn all(book: &mut Book, sheet: &Sheet) -> Result<Vec<Table>, Refused> {
    let mut tables = Vec::new();
    for relation in relations(&mut book.package, &sheet.part)? {
        let (Some(part), "table") = (relation.part, relation.kind.as_str()) else { continue };
        let xml = book.package.read(&part)?;
        let tag = xml::root(&xml)?;
        let count = |name, otherwise| tag.get(name).map_or(Some(otherwise), |n| n.parse().ok());
        let columns = find_all(&xml, "tableColumn")?;
        let table = || {
            Some(Table {
                name: tag.get("displayName").or(tag.get("name")).unwrap_or_default().into(),
                area: Area::parse(tag.get("ref")?)?,
                headers: count("headerRowCount", 1)?,
                totals: count("totalsRowCount", 0)?,
                columns: columns.iter().filter_map(|c| c.tag.get("name").map(plain)).collect(),
                part: part.clone(),
            })
        };
        tables.push(table().ok_or_else(|| broken("a table has no area"))?);
    }
    Ok(tables)
}

/// A name in a table with its line breaks, which are written as `_x000a_`.
fn plain(name: &str) -> String {
    name.replace("_x000a_", "\n").replace("_x000A_", "\n")
}

/// Gives the columns of tables their new names when `edits` change them.
pub fn rename_columns(
    book: &mut Book,
    sheet: &Sheet,
    edits: &BTreeMap<Place, CellEdit>,
) -> Result<(), Refused> {
    for mut table in all(book, sheet)? {
        if table.headers == 0 {
            continue;
        }
        let mut old_names = Vec::new();
        for (number, column) in (table.area.first.column..=table.area.last.column).enumerate() {
            let edit = edits.get(&Place::new(table.area.first.row, column));
            let Some(new) = edit.and_then(|edit| edit.new.as_ref()) else { continue };
            let (New::Content(Content::Text(new)), Some(old)) = (new, table.columns.get(number))
            else {
                return Err(Refused::Cuts(Whole::Table));
            };
            if new != old {
                old_names.push(old.clone());
                table.columns[number] = new.clone();
            }
        }
        if old_names.is_empty() {
            continue;
        }
        let mut names: Vec<String> = table.columns.iter().map(|name| name.to_lowercase()).collect();
        names.sort();
        let are_good = names.windows(2).all(|two| two[0] != two[1]) && !names[0].is_empty();
        // Formulas name the columns too, such as `Sales[Amount]`.
        if !are_good || old_names.iter().any(|name| is_named(book, name).unwrap_or(true)) {
            return Err(Refused::Cuts(Whole::Table));
        }
        let mut names = table.columns.iter().map(|name| name.replace('\n', "_x000a_"));
        let xml = xml::replace(&book.package.read(&table.part)?, "tableColumn", |column| {
            let name = names.next().unwrap_or_default();
            Ok(Some(column.tag.clone().with("name", name).around(column.inner)))
        })?;
        book.package.write(&table.part, xml)?;
    }
    Ok(())
}

/// Whether a formula somewhere may name this column.
fn is_named(book: &mut Book, column: &str) -> Result<bool, Refused> {
    let name = format!("[{}]", xml::escaped(column)).to_lowercase();
    for part in book.package.names() {
        let has_formulas = part.starts_with("xl/") && part.ends_with(".xml");
        if has_formulas && book.package.read(&part)?.to_lowercase().contains(&name) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Refuses what would leave a table without its first or last row, or a formula without its column.
pub fn check(book: &mut Book, tables: &[Table], shift: &Shift) -> Result<(), Refused> {
    for table in tables {
        let is_fine = match shift.axis {
            Axis::Rows => keeps_its_rows(table, shift),
            Axis::Columns => !shift.cuts(table.area) || can_change_columns(book, table, shift)?,
        };
        if !is_fine {
            return Err(Refused::Cuts(Whole::Table));
        }
    }
    Ok(())
}

fn keeps_its_rows(table: &Table, shift: &Shift) -> bool {
    let Area { first, last } = table.area;
    let start = first.row + table.headers;
    let end = last.row.saturating_sub(table.totals);
    let stays = |row| shift.position(row).is_some();
    (first.row..start).all(stays)
        && (end + 1..=last.row).all(stays)
        && shift.span(start, end.max(start)).is_some()
}

fn can_change_columns(book: &mut Book, table: &Table, shift: &Shift) -> Result<bool, Refused> {
    let xml = book.package.read(&table.part)?;
    // These count the columns, or have them from a database.
    let is_simple = find_all(&xml, "filterColumn")?.is_empty()
        && find_all(&xml, "sortState")?.is_empty()
        && xml::root(&xml)?.get("tableType").is_none_or(|kind| kind == "worksheet");
    if !is_simple || shift.area(table.area).is_none() {
        return Ok(false);
    }
    for (number, name) in table.columns.iter().enumerate() {
        let column = table.area.first.column + number as u32;
        if shift.position(column).is_none() && is_named(book, name)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Columns came or went in the middle of a table. The rest of `tables`, as they were before, moved already.
pub fn change_columns(
    book: &mut Book,
    sheet: &Sheet,
    tables: &[Table],
    shift: &Shift,
) -> Result<(), Refused> {
    let is_changed = |table: &&Table| shift.axis == Axis::Columns && shift.cuts(table.area);
    for table in tables.iter().filter(is_changed) {
        let first = table.area.first.column;
        let xml = book.package.read(&table.part)?;
        let columns = find_all(&xml, "tableColumn")?;
        let ids = columns.iter().filter_map(|column| column.tag.get("id")?.parse::<u32>().ok());
        let highest = ids.max().unwrap_or(0);
        let mut new = Vec::new();
        let mut headers = BTreeMap::new();
        for (number, column) in (first..).zip(&columns) {
            if number == shift.at && !shift.removes {
                for added in 0..shift.count {
                    let name = free_name(&table.columns, added);
                    let tag = Tag::new(&column.tag.name).with("id", highest + 1 + added);
                    new.push(tag.with("name", &name).around(""));
                    let header = Some(New::Content(Content::Text(name)));
                    let at = Place::new(table.area.first.row, shift.at + added);
                    headers.insert(at, CellEdit { new: header, ..CellEdit::default() });
                }
            }
            if shift.position(number).is_some() {
                new.push(column.raw.into());
            }
        }
        let xml = xml::replace(&xml, "tableColumns", |list| {
            Ok(Some(list.tag.clone().with("count", new.len()).around(&new.concat())))
        })?;
        book.package.write(&table.part, xml)?;
        if table.headers > 0 {
            crate::cells::edit(book, &sheet.name, &headers)?;
        }
    }
    Ok(())
}

/// The name of the new column `added`, as Excel would call it.
fn free_name(names: &[String], added: u32) -> String {
    let is_free = |name: &String| names.iter().all(|other| !other.eq_ignore_ascii_case(name));
    let free = (1u32..).map(|number| format!("Column{number}")).filter(is_free);
    free.take(added as usize + 1).last().unwrap_or_default()
}

//! Takes a sheet out of a file, with everything that only this sheet uses. What other sheets say about it becomes
//! `#REF!`, as in Excel.

use crate::book::{Book, Sheet};
use crate::moving::{self, Change};
use crate::package::broken;
use crate::xml::{self, Tag, find_all};
use crate::{Refused, Whole, tables};

pub fn remove(book: &mut Book, name: &str) -> Result<(), Refused> {
    let sheet = book.sheet(name)?;
    let used = book.used_by(&sheet.part)?;
    check(book, &sheet)?;
    for relation in &used {
        match relation.kind.as_str() {
            // Other parts of the file know them, and would look for them.
            "pivotTable" => return Err(Refused::Cuts(Whole::Pivot)),
            "slicer" | "timeline" => return Err(Refused::Unknown(relation.kind.clone())),
            _ => {}
        }
    }
    let tables = tables::all(book, &sheet)?.into_iter().map(|table| table.name).collect();
    let index = book.sheets.iter().position(|other| *other == sheet).unwrap_or(0);
    book.sheets.remove(index);
    forget_in_workbook(book, &sheet, index)?;
    let mut parts: Vec<String> = used.into_iter().filter_map(|relation| relation.part).collect();
    parts.push(sheet.part.clone());
    let mut others = vec![book.workbook.clone()];
    others.extend(book.sheets.iter().map(|other| other.part.clone()));
    for other in others {
        let kept = book.used_by(&other)?;
        parts.retain(|part| kept.iter().all(|it| it.part.as_ref() != Some(part)));
    }
    book.remove_parts(&parts)?;
    moving::apply(book, &Change::Remove { sheet: sheet.name, tables })
}

fn check(book: &mut Book, sheet: &Sheet) -> Result<(), Refused> {
    // Macros have a part for each sheet, in a form that only Excel can write.
    if book.package.names().iter().any(|part| part.ends_with("vbaproject.bin")) {
        return Err(Refused::Unknown("macros".into()));
    }
    let workbook = book.package.read(&book.workbook)?;
    let is_other = |tag: &Tag| tag.get("name") != Some(&sheet.name);
    let sheets = find_all(&workbook, "sheet")?;
    match sheets.iter().any(|entry| is_other(&entry.tag) && is_seen(&entry.tag)) {
        true => Ok(()),
        false => Err(Refused::LastSheet),
    }
}

/// The list of sheets, the names that are only for this one, and which sheet shows first.
fn forget_in_workbook(book: &mut Book, sheet: &Sheet, index: usize) -> Result<(), Refused> {
    let workbook = book.workbook.clone();
    let old = book.package.read(&workbook)?;
    let entries = find_all(&old, "sheet")?;
    let entry = entries.iter().find(|entry| entry.tag.get("name") == Some(&sheet.name));
    let entry = entry.ok_or_else(|| broken("a sheet is not in the list"))?;
    for view in find_all(&old, "customWorkbookView")? {
        if view.tag.get("activeSheetId") == entry.tag.get("sheetId") {
            return Err(Refused::Unknown("customWorkbookView".into()));
        }
    }
    let id = entry.tag.relation().ok_or_else(|| broken("a sheet has no part"))?.to_string();
    let mut new = xml::replace(&old, "sheet", |entry| {
        Ok((entry.tag.get("name") == Some(&sheet.name)).then(String::new))
    })?;
    new = xml::replace(&new, "definedName", |name| {
        let Some(number) = name.tag.get("localSheetId") else { return Ok(None) };
        let number: usize = number.parse().map_err(|_| broken("a name is for no sheet"))?;
        Ok(match number {
            number if number == index => Some(String::new()),
            number if number > index => {
                Some(name.tag.clone().with("localSheetId", number - 1).around(name.inner))
            }
            _ => None,
        })
    })?;
    new = xml::replace(&new, "definedNames", |names| {
        Ok(names.inner.trim().is_empty().then(String::new))
    })?;
    let are_seen: Vec<bool> = find_all(&new, "sheet")?.iter().map(|it| is_seen(&it.tag)).collect();
    let first = are_seen.iter().position(|is_seen| *is_seen).unwrap_or(0);
    new = xml::replace(&new, "workbookView", |view| {
        let mut tag = view.tag.clone();
        for key in ["activeTab", "firstSheet"] {
            let Some(at) = view.tag.get(key).and_then(|at| at.parse::<usize>().ok()) else {
                continue;
            };
            let at = if at > index { at - 1 } else { at };
            tag.set(key, if are_seen.get(at) == Some(&true) { at } else { first });
        }
        Ok(Some(tag.around(view.inner)))
    })?;
    book.package.write(&workbook, new)?;
    book.remove_relation(&workbook, &id)
}

fn is_seen(tag: &Tag) -> bool {
    !matches!(tag.get("state"), Some("hidden" | "veryHidden"))
}

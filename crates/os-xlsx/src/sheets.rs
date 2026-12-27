//! Adds and renames sheets, and merges cells.

use std::collections::BTreeMap;

use crate::book::{Book, Sheet};
use crate::broken;
use crate::cells::{self, New};
use crate::moving::{self, Change};
use crate::place::Area;
use crate::reference::same_sheet;
use crate::xml::{self, Tag, find_all, insert_after};
use crate::{Content, Refused, Whole, tables};

/// What stands before the merged cells in the part of a sheet.
const BEFORE_MERGED: [&str; 14] = [
    "sheetPr",
    "dimension",
    "sheetViews",
    "sheetFormatPr",
    "cols",
    "sheetData",
    "sheetCalcPr",
    "sheetProtection",
    "protectedRanges",
    "scenarios",
    "autoFilter",
    "sortState",
    "dataConsolidate",
    "customSheetViews",
];
const SHEET_TYPE: [&str; 2] = [
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
];

pub fn add(book: &mut Book, name: &str) -> Result<(), Refused> {
    check_name(book, name, None)?;
    let mut number = book.sheets.len() + 1;
    while book.package.has(&format!("xl/worksheets/sheet{number}.xml")) {
        number += 1;
    }
    let part = format!("xl/worksheets/sheet{number}.xml");
    let old = book.package.read(&book.workbook)?;
    let list = find_all(&old, "sheets")?.into_iter().next();
    let list = list.ok_or_else(|| broken("it has no sheets"))?;
    let sheets = find_all(list.inner, "sheet")?;
    let ids = sheets.iter().filter_map(|sheet| sheet.tag.get("sheetId")?.parse::<u32>().ok());
    let id = ids.max().unwrap_or(0) + 1;
    // The new entry is like the last one, which also has the right prefixes.
    let last = sheets.last().ok_or_else(|| broken("it has no sheets"))?;
    let root = xml::root(&old)?;
    let namespace = match root.name.split_once(':') {
        Some((prefix, _)) => root.get(&format!("xmlns:{prefix}")),
        None => root.get("xmlns"),
    };
    let xml = Tag::new("worksheet")
        .with("xmlns", namespace.ok_or_else(|| broken("the workbook has no namespace"))?)
        .around("<sheetData/>");
    let workbook = book.workbook.clone();
    let relation = book.add_part(&workbook, &part, SHEET_TYPE, xml)?;
    let mut entry = last.tag.clone();
    for (key, value) in &mut entry.attributes {
        if key.contains(':') && xml::local(key) == "id" {
            *value = relation.clone();
        }
    }
    entry.remove("state");
    entry.set("name", name);
    entry.set("sheetId", id);
    let new = xml::replace(&old, "sheets", |list| {
        Ok(Some(list.tag.clone().around(&format!("{}{}", list.inner, entry.clone().around("")))))
    })?;
    book.package.write(&workbook, new)?;
    book.sheets.push(Sheet { name: name.into(), part, has_cells: true });
    Ok(())
}

pub fn rename(book: &mut Book, from: &str, to: &str) -> Result<(), Refused> {
    let sheet = book.sheet(from)?;
    check_name(book, to, Some(&sheet))?;
    moving::apply(book, &Change::Rename { from: sheet.name.clone(), to: to.into() })?;
    let old = book.package.read(&book.workbook)?;
    let new = xml::replace(&old, "sheet", |entry| {
        let is_it = entry.tag.get("name") == Some(&sheet.name);
        Ok(is_it.then(|| entry.tag.clone().with("name", to).around(entry.inner)))
    })?;
    book.package.write(&book.workbook.clone(), new)?;
    for other in &mut book.sheets {
        if *other == sheet {
            other.name = to.into();
        }
    }
    Ok(())
}

fn check_name(book: &Book, name: &str, itself: Option<&Sheet>) -> Result<(), Refused> {
    let is_taken = |sheet: &Sheet| Some(sheet) != itself && same_sheet(&sheet.name, name);
    let is_good = is_good_name(name) && !book.sheets.iter().any(is_taken);
    is_good.then_some(()).ok_or_else(|| Refused::SheetName(name.into()))
}

/// The rules of Excel for the name of a sheet. It doesn't open a file that breaks them.
pub fn is_good_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.encode_utf16().count() <= 31
        && !name.contains(['\\', '/', '?', '*', '[', ']', ':'])
        && !name.contains(char::is_control)
        && !name.starts_with('\'')
        && !name.ends_with('\'')
        && !same_sheet(name, "History")
}

pub fn merge(book: &mut Book, name: &str, area: Area) -> Result<(), Refused> {
    let sheet = book.sheet(name)?;
    if !area.is_in_the_sheet() || area.count() < 2 {
        return Err(Refused::NoRoom);
    }
    let xml = book.package.read(&sheet.part)?;
    if merged_areas(&xml)?.iter().any(|other| other.touches(&area)) {
        return Err(Refused::Cuts(Whole::Merged));
    }
    if tables::all(book, &sheet)?.iter().any(|table| table.area.touches(&area)) {
        return Err(Refused::Cuts(Whole::Table));
    }
    // Only cells that are there have something to lose.
    let mut edits = BTreeMap::new();
    crate::cell::each(&xml, |cell| {
        if area.has(cell.at) && cell.at != area.first && !cell.inner.is_empty() {
            edits.insert(cell.at, New::Content(Content::Empty).into());
        }
        Ok(())
    })?;
    cells::edit(book, name, &edits)?;
    let xml = book.package.read(&sheet.part)?;
    let entry = |list: &Tag| Tag::new(&list.sibling("mergeCell")).with("ref", area).around("");
    let has_some = !find_all(&xml, "mergeCells")?.is_empty();
    let xml = if has_some {
        xml::replace(&xml, "mergeCells", |list| {
            let count = find_all(list.inner, "mergeCell")?.len() + 1;
            let new = format!("{}{}", list.inner, entry(&list.tag));
            Ok(Some(list.tag.clone().with("count", count).around(&new)))
        })?
    } else {
        let root = xml::root(&xml)?;
        let list = Tag::new(&root.sibling("mergeCells")).with("count", 1);
        let new = list.clone().around(&entry(&list));
        insert_after(&xml, &BEFORE_MERGED, &new)?
    };
    Ok(book.package.write(&sheet.part, xml)?)
}

pub fn unmerge(book: &mut Book, name: &str, area: Area) -> Result<(), Refused> {
    let sheet = book.sheet(name)?;
    let xml = book.package.read(&sheet.part)?;
    let xml = xml::replace(&xml, "mergeCells", |list| {
        let all = find_all(list.inner, "mergeCell")?;
        let is_kept = |tag: &Tag| tag.get("ref").and_then(Area::parse) != Some(area);
        let kept: Vec<&str> =
            all.iter().filter(|cell| is_kept(&cell.tag)).map(|cell| cell.raw).collect();
        if kept.is_empty() {
            // Excel wants at least one in the list.
            return Ok(Some(String::new()));
        }
        Ok(Some(list.tag.clone().with("count", kept.len()).around(&kept.concat())))
    })?;
    Ok(book.package.write(&sheet.part, xml)?)
}

fn merged_areas(xml: &str) -> Result<Vec<Area>, Refused> {
    let all = find_all(xml, "mergeCell")?;
    Ok(all.iter().filter_map(|cell| Area::parse(cell.tag.get("ref")?)).collect())
}

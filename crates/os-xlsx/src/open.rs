//! Reads a file for a screen: what is in the cells and what they look like. It leaves out all that nobody would see
//! there, and so nothing here is ever the base for a new file.

use std::collections::BTreeMap;

use crate::book::{Book, Sheet};
use crate::cell::{self, Cell};
use crate::charts::{self, Chart};
use crate::columns::{self, Columns};
use crate::comments;
use crate::formula::{Found, rewrite};
use crate::looks::{self, Look};
use crate::package::broken;
use crate::place::{Area, Place};
use crate::reference::quoted;
use crate::xml::{self, find_all};
use crate::{Content, Refused, shared, tables};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Opened {
    pub sheets: Vec<OpenSheet>,
    /// By the numbers that cells and columns have.
    pub looks: Vec<Look>,
    pub names: Vec<Name>,
    /// Its days count from 1904 and not from 1900, as in old files of the Mac.
    pub is_from_1904: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OpenSheet {
    pub name: String,
    pub is_hidden: bool,
    /// Row by row. Also those that only have a look.
    pub cells: Vec<OpenCell>,
    pub columns: Vec<Columns>,
    pub merged: Vec<Area>,
    /// How many rows and columns at the start stay when somebody scrolls.
    pub frozen: Place,
    pub comments: BTreeMap<Place, String>,
    pub charts: Vec<Chart>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OpenCell {
    pub at: Place,
    pub content: Content,
    /// The number of its look.
    pub look: usize,
    /// For a formula: what the last program has calculated.
    pub result: Option<Content>,
}

/// A name for cells or for a formula, as in `=Price * 2`.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub name: String,
    /// The number of the sheet that it is for, or `None` for all of them.
    pub sheet: Option<usize>,
    pub formula: String,
}

/// Reads all of the file. It can be hostile, so call it where a crash or a long wait does no harm.
pub fn open(bytes: &[u8]) -> Result<Opened, Refused> {
    let mut book = Book::open(bytes)?;
    let workbook = book.package.read(&book.workbook)?;
    let texts = shared_texts(&mut book)?;
    let mut opened = Opened { looks: looks::read_all(&mut book)?, ..Opened::default() };
    opened.is_from_1904 = find_all(&workbook, "workbookPr")?
        .iter()
        .any(|properties| matches!(properties.tag.get("date1904"), Some("1" | "true")));
    let is_hidden =
        |entry: &xml::Element| matches!(entry.tag.get("state"), Some("hidden" | "veryHidden"));
    let hidden: Vec<bool> = find_all(&workbook, "sheet")?.iter().map(is_hidden).collect();
    let all = book.sheets.clone();
    // The numbers of sheets in names count those without cells too.
    let mut numbers = Vec::new();
    for (sheet, is_hidden) in all.iter().zip(hidden) {
        numbers.push(sheet.has_cells.then_some(opened.sheets.len()));
        if sheet.has_cells {
            let read = read_sheet(&mut book, sheet, &texts)?;
            opened.names.extend(names_of_tables(&mut book, sheet)?);
            opened.sheets.push(OpenSheet { is_hidden, ..read });
        }
    }
    for name in find_all(&workbook, "definedName")? {
        let Some(text) = name.tag.get("name") else { continue };
        let number = name.tag.get("localSheetId").map(|number| number.parse::<usize>());
        let sheet = match number {
            None => None,
            Some(number) => {
                match number.ok().and_then(|number| numbers.get(number).copied().flatten()) {
                    Some(sheet) => Some(sheet),
                    None => continue,
                }
            }
        };
        let formula = for_people(&xml::text(name.inner)?);
        opened.names.push(Name { name: text.into(), sheet, formula });
    }
    Ok(opened)
}

fn read_sheet(book: &mut Book, sheet: &Sheet, texts: &[String]) -> Result<OpenSheet, Refused> {
    let xml = shared::unshare(&book.package.read(&sheet.part)?)?;
    let mut filled = shared::filled_areas(&xml)?;
    let mut cells = Vec::new();
    cell::each(&xml, |cell| {
        // The rows come in order, so these are done.
        filled.retain(|area| area.last.row >= cell.at.row);
        let look = cell.tag.get("s").and_then(|look| look.parse().ok()).unwrap_or(0);
        let value = content(&cell, texts)?;
        let formula = match &cell.formula {
            Some(formula) => Some(xml::text(formula.inner)?).filter(|text| !text.is_empty()),
            None => None,
        };
        let (content, result) = match formula {
            Some(formula) => (Content::Formula(for_people(&formula)), Some(value)),
            // The formula of another cell put this here.
            None if filled.iter().any(|area| area.has(cell.at)) => (Content::Empty, Some(value)),
            None => (value, None),
        };
        if content != Content::Empty || look != 0 || result.is_some() {
            cells.push(OpenCell { at: cell.at, content, look, result });
        }
        Ok(())
    })?;
    let merged = find_all(&xml, "mergeCell")?;
    let merged = merged.iter().filter_map(|merged| Area::parse(merged.tag.get("ref")?)).collect();
    let mut frozen = Place::new(0, 0);
    for pane in find_all(&xml, "pane")? {
        if matches!(pane.tag.get("state"), Some("frozen" | "frozenSplit")) {
            let count = |name| pane.tag.get(name).and_then(|count| count.parse().ok()).unwrap_or(0);
            frozen = Place::new(count("ySplit"), count("xSplit"));
        }
    }
    let (name, columns) = (sheet.name.clone(), columns::read(&xml)?);
    Ok(OpenSheet {
        name,
        is_hidden: false,
        cells,
        columns,
        merged,
        frozen,
        // A file opens also when these are broken, because it can do without them.
        comments: comments::read(book, sheet).unwrap_or_default(),
        charts: charts::read(book, sheet).unwrap_or_default(),
    })
}

/// What a cell has, or what its formula had as its result.
fn content(cell: &Cell, texts: &[String]) -> Result<Content, Refused> {
    if cell.tag.get("t") == Some("inlineStr") {
        let text = find_all(cell.inner, "is")?.first().map(|text| words(text.inner)).transpose()?;
        return Ok(Content::Text(text.unwrap_or_default()));
    }
    let Some(value) = &cell.value else { return Ok(Content::Empty) };
    Ok(match cell.tag.get("t") {
        Some("s") => {
            let text = value.trim().parse::<usize>().ok().and_then(|number| texts.get(number));
            Content::Text(text.ok_or_else(|| broken("a shared text is missing"))?.clone())
        }
        Some("str") => Content::Text(unwritten(value)),
        // A day in words, which only few programs write.
        Some("d") => Content::Text(value.clone()),
        _ => cell.result().unwrap_or_else(|| Content::Text(value.clone())),
    })
}

fn shared_texts(book: &mut Book) -> Result<Vec<String>, Refused> {
    let workbook = book.workbook.clone();
    let all = crate::book::relations(&mut book.package, &workbook)?;
    let part = all.into_iter().find(|part| part.kind == "sharedStrings").and_then(|it| it.part);
    let Some(part) = part.filter(|part| book.package.has(part)) else { return Ok(Vec::new()) };
    let xml = book.package.read(&part)?;
    find_all(&xml, "si")?.iter().map(|text| words(text.inner)).collect()
}

/// The words of a text, which can be in several pieces with different letters. Signs for how to say it aloud are no
/// part of it.
pub fn words(inner: &str) -> Result<String, Refused> {
    let spoken = xml::replace(inner, "rPh", |_| Ok(Some(String::new())))?;
    let mut words = String::new();
    for piece in find_all(&spoken, "t")? {
        words.push_str(&xml::text(piece.inner)?);
    }
    Ok(unwritten(&words))
}

/// Excel writes `_x0007_` for a letter that XML can't have.
fn unwritten(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("_x") {
        let code = rest.get(at + 2..at + 6).and_then(|code| u32::from_str_radix(code, 16).ok());
        let letter = code.and_then(char::from_u32).filter(|_| rest[at + 6..].starts_with('_'));
        let end = at + if letter.is_some() { 7 } else { 2 };
        out.push_str(&rest[..if letter.is_some() { at } else { end }]);
        out.extend(letter);
        rest = &rest[end..];
    }
    out + rest
}

/// The formula without what only files have in front of newer functions.
fn for_people(formula: &str) -> String {
    if !formula.contains("_xl") {
        return formula.into();
    }
    rewrite(formula, &mut |found| {
        let (Found::Function(name) | Found::Name(None, name)) = found else { return None };
        let plain = name.strip_prefix("_xlfn.")?;
        let plain = plain.strip_prefix("_xlws.").unwrap_or(plain);
        Some(plain.strip_prefix("_xlpm.").unwrap_or(plain).into())
    })
}

/// A formula can say `Prices[Amount]` for a column of a table. That is a name for these cells.
fn names_of_tables(book: &mut Book, sheet: &Sheet) -> Result<Vec<Name>, Refused> {
    let mut names = Vec::new();
    for table in tables::all(book, sheet)? {
        let (first, last) = (table.area.first, table.area.last);
        let top = first.row + table.headers;
        let Some(bottom) = last.row.checked_sub(table.totals).filter(|row| *row >= top) else {
            continue;
        };
        let name = |name: String, first: Place, last: Place| Name {
            name,
            sheet: None,
            formula: format!("{}!{}", quoted(&sheet.name), Area::new(first, last).fixed()),
        };
        let inside = (Place::new(top, first.column), Place::new(bottom, last.column));
        names.push(name(table.name.clone(), inside.0, inside.1));
        names.push(name(format!("{}[#All]", table.name), first, last));
        for (column, title) in (first.column..=last.column).zip(&table.columns) {
            let place = |row| Place::new(row, column);
            names.push(name(format!("{}[{title}]", table.name), place(top), place(bottom)));
        }
    }
    Ok(names)
}

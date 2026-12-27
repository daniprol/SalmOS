//! How wide the columns are. A file has one `<col>` for several columns that are the same.

use std::ops::RangeInclusive;

use crate::Refused;
use crate::book::Book;
use crate::place::COLUMNS;
use crate::xml::{self, Tag, find_all};

/// Columns that are the same. Both ends count from 0.
#[derive(Debug, Clone, PartialEq)]
pub struct Columns {
    pub first: u32,
    pub last: u32,
    /// In letters. `None` for the usual width.
    pub width: Option<f64>,
    pub is_hidden: bool,
    /// The number of the style for cells that are not there yet.
    pub style: Option<usize>,
}

/// The widest that Excel has.
const WIDEST: f64 = 255.0;
const BEFORE: [&str; 4] = ["sheetPr", "dimension", "sheetViews", "sheetFormatPr"];

pub fn read(xml: &str) -> Result<Vec<Columns>, Refused> {
    let columns = find_all(xml, "col")?.into_iter().filter_map(|column| {
        let (first, last) = ends(&column.tag)?;
        let is_on = |name| matches!(column.tag.get(name), Some("1" | "true"));
        Some(Columns {
            first,
            last,
            width: column.tag.get("width").and_then(|width| width.parse().ok()),
            is_hidden: is_on("hidden"),
            style: column.tag.get("style").and_then(|style| style.parse().ok()),
        })
    });
    Ok(columns.collect())
}

/// The first and the last column of a `<col>`, from 0.
fn ends(tag: &Tag) -> Option<(u32, u32)> {
    let end = |name| tag.get(name)?.parse::<u32>().ok()?.checked_sub(1);
    let (first, last) = (end("min")?, end("max")?);
    (first <= last && last < COLUMNS).then_some((first, last))
}

pub fn set_width(
    book: &mut Book,
    sheet: &str,
    columns: RangeInclusive<u32>,
    width: f64,
) -> Result<(), Refused> {
    let (first, last) = columns.into_inner();
    if first > last || last >= COLUMNS || !(0.0..=WIDEST).contains(&width) {
        return Err(Refused::NoRoom);
    }
    let sheet = book.sheet(sheet)?;
    let xml = book.package.read(&sheet.part)?;
    let part =
        |tag: &Tag, first: u32, last: u32| tag.clone().with("min", first + 1).with("max", last + 1);
    let mut new: Vec<(u32, Tag)> = Vec::new();
    // The next column that has no `<col>` yet.
    let mut next = first;
    let wide = |tag: Tag| {
        let mut tag = tag.with("width", width).with("customWidth", 1);
        tag.remove("bestFit");
        tag
    };
    let like = Tag::new(&xml::root(&xml)?.sibling("col"));
    for column in find_all(&xml, "col")? {
        let Some((from, to)) = ends(&column.tag) else { continue };
        if to < first || from > last {
            new.push((from, column.tag));
            continue;
        }
        if from < first {
            new.push((from, part(&column.tag, from, first - 1)));
        }
        let (start, end) = (from.max(first), to.min(last));
        if next < start {
            new.push((next, wide(part(&like, next, start - 1))));
        }
        new.push((start, wide(part(&column.tag, start, end))));
        next = end + 1;
        if to > last {
            new.push((last + 1, part(&column.tag, last + 1, to)));
        }
    }
    if next <= last {
        new.push((next, wide(part(&like, next, last))));
    }
    new.sort_by_key(|(first, _)| *first);
    let inner: String = new.into_iter().map(|(_, tag)| tag.around("")).collect();
    let xml = match find_all(&xml, "cols")?.is_empty() {
        true => {
            let list = Tag::new(&like.sibling("cols")).around(&inner);
            xml::insert_after(&xml, &BEFORE, &list)?
        }
        false => xml::replace(&xml, "cols", |old| Ok(Some(old.tag.clone().around(&inner))))?,
    };
    Ok(book.package.write(&sheet.part, xml)?)
}

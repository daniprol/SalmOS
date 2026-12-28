//! Puts values, formulas and formats into cells. Cells that nobody changes are copied as they are written.

use std::collections::BTreeMap;
use std::collections::btree_map::Range;
use std::iter::Peekable;

use crate::book::Book;
use crate::broken;
use crate::cell::{Cell, row_of};
use crate::looks::Look;
use crate::place::{Area, Place};
use crate::styles::Styles;
use crate::xml::{self, Element, Pieces, Tag};
use crate::{Content, Refused, Whole, shared, tables};

/// What happens to a cell.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellEdit {
    pub new: Option<New>,
    /// The code of a number format.
    pub format: Option<String>,
    /// A whole look, before `format` changes it.
    pub look: Option<Look>,
}

impl From<New> for CellEdit {
    fn from(new: New) -> Self {
        Self { new: Some(new), ..Self::default() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum New {
    Content(Content),
    /// Another saved result for the formula, which stays. `None` when nobody knows it.
    Result(Option<Content>),
}

/// The person changes cells.
pub fn edit(
    book: &mut Book,
    sheet: &str,
    edits: &BTreeMap<Place, CellEdit>,
) -> Result<(), Refused> {
    let sheet = book.sheet(sheet)?;
    let mut xml = book.package.read(&sheet.part)?;
    let has_new = |at: Place| edits.get(&at).is_some_and(|edit| edit.new.is_some());
    for area in shared::filled_areas(&xml)? {
        // A formula for one cell only is replaced like every other.
        if area.count() > 1 && edits.keys().any(|at| area.has(*at) && has_new(*at)) {
            return Err(Refused::Cuts(Whole::Array));
        }
    }
    for merged in xml::find_all(&xml, "mergeCell")? {
        let area = merged.tag.get("ref").and_then(Area::parse);
        let is_covered = |at: &Place| area.is_some_and(|area| area.has(*at) && area.first != *at);
        if edits.keys().any(|at| is_covered(at) && has_new(*at)) {
            return Err(Refused::Cuts(Whole::Merged));
        }
    }
    if shared::has_origin(&xml, has_new)? {
        xml = shared::unshare(&xml)?;
    }
    tables::rename_columns(book, &sheet, edits)?;
    let mut styles = Styles::read(book)?;
    let xml = write(&xml, edits, &mut styles)?;
    styles.finish(book)?;
    Ok(book.package.write(&sheet.part, xml)?)
}

/// The sheet with all `edits`.
pub fn write(
    xml: &str,
    edits: &BTreeMap<Place, CellEdit>,
    styles: &mut Styles,
) -> Result<String, Refused> {
    let (Some((first, _)), Some((last, _))) = (edits.first_key_value(), edits.last_key_value())
    else {
        return Ok(xml.into());
    };
    let columns = || edits.keys().map(|at| at.column);
    let corners = [columns().min().unwrap_or(0), columns().max().unwrap_or(0)];
    let area = Area::new(Place::new(first.row, corners[0]), Place::new(last.row, corners[1]));
    if !area.is_in_the_sheet() {
        return Err(Refused::NoRoom);
    }
    let mut writer = Writer { out: String::with_capacity(xml.len()), columns: Vec::new(), styles };
    let mut rest = edits.range(..).peekable();
    let mut pieces = Pieces::new(xml);
    while let Some(piece) = pieces.read()? {
        match piece.name() {
            "dimension" => writer.dimension(Tag::read(&piece)?, area),
            "col" => {
                writer.columns.push(Tag::read(&piece)?);
                writer.out.push_str(piece.raw);
            }
            "sheetData" => writer.sheet_data(pieces.element(&piece)?, &mut rest)?,
            _ => writer.out.push_str(piece.raw),
        }
    }
    Ok(writer.out)
}

type Edits<'e> = Peekable<Range<'e, Place, CellEdit>>;

struct Writer<'w> {
    out: String,
    /// The `<col>` elements, for the style of new cells.
    columns: Vec<Tag>,
    styles: &'w mut Styles,
}

impl Writer<'_> {
    /// The rows of the sheet, with the edits in them. Rows that get their first cell are put in their place.
    fn sheet_data(&mut self, data: Element, rest: &mut Edits) -> Result<(), Refused> {
        let mut tag = data.tag.clone();
        tag.is_empty = false;
        tag.write(&mut self.out);
        let mut rows = Pieces::new(data.inner);
        // The number of the row after the last one so far.
        let mut next = 0;
        while let Some(piece) = rows.read()? {
            if piece.name() != "row" {
                self.out.push_str(piece.raw);
                continue;
            }
            let element = rows.element(&piece)?;
            let row = row_of(&element.tag, next)?;
            if row < next {
                return Err(broken("the rows are not in their order"));
            }
            self.new_rows(rest, Some(row), &tag)?;
            self.row(element, row, rest)?;
            next = row + 1;
        }
        self.new_rows(rest, None, &tag)?;
        self.out.push_str(&format!("</{}>", tag.name));
        Ok(())
    }

    /// The area with all cells of the sheet can be larger now.
    fn dimension(&mut self, mut tag: Tag, new: Area) {
        if let Some(old) = tag.get("ref").and_then(Area::parse) {
            let [first, last] = [old.first, new.first];
            let start = Place::new(first.row.min(last.row), first.column.min(last.column));
            let [first, last] = [old.last, new.last];
            let end = Place::new(first.row.max(last.row), first.column.max(last.column));
            tag.set("ref", Area::new(start, end));
        }
        tag.write(&mut self.out);
    }

    /// Writes the rows before `end` that the sheet doesn't have yet.
    fn new_rows(&mut self, rest: &mut Edits, end: Option<u32>, data: &Tag) -> Result<(), Refused> {
        while let Some((at, _)) = rest.peek()
            && end.is_none_or(|end| at.row < end)
        {
            let row = at.row;
            let tag = Tag::new(&data.sibling("row")).with("r", row + 1);
            self.row(Element { raw: "", tag, inner: "" }, row, rest)?;
        }
        Ok(())
    }

    fn row(&mut self, element: Element, row: u32, rest: &mut Edits) -> Result<(), Refused> {
        if rest.peek().is_none_or(|(at, _)| at.row != row) {
            self.out.push_str(element.raw);
            return Ok(());
        }
        let mut tag = element.tag;
        // Only a hint about its cells, which may be wrong now.
        tag.remove("spans");
        tag.is_empty = false;
        tag.write(&mut self.out);
        let mut pieces = Pieces::new(element.inner);
        let mut next = Place::new(row, 0);
        while let Some(piece) = pieces.read()? {
            if piece.name() != "c" {
                self.out.push_str(piece.raw);
                continue;
            }
            let element = pieces.element(&piece)?;
            let raw = element.raw;
            let cell = Cell::read(element, next)?;
            if cell.at.row != row || cell.at < next {
                return Err(broken("the cells are not in their order"));
            }
            next = Place::new(row, cell.at.column + 1);
            self.new_cells(rest, cell.at, &tag)?;
            match rest.next_if(|(at, _)| **at == cell.at) {
                None => self.out.push_str(raw),
                Some((_, edit)) => self.out.push_str(&cell.write(edit, self.styles)?),
            }
        }
        self.new_cells(rest, Place::new(row + 1, 0), &tag)?;
        self.out.push_str(&format!("</{}>", tag.name));
        Ok(())
    }

    /// Writes the cells before `end` that the row doesn't have yet.
    fn new_cells(&mut self, rest: &mut Edits, end: Place, row: &Tag) -> Result<(), Refused> {
        while let Some((at, edit)) = rest.next_if(|(at, _)| **at < end) {
            if *edit == New::Content(Content::Empty).into() {
                continue;
            }
            let mut tag = Tag::new(&row.sibling("c")).with("r", at);
            if let Some(style) = self.style_of(row, at.column) {
                tag.set("s", style);
            }
            let cell = Cell { at: *at, tag, inner: "", formula: None, value: None };
            self.out.push_str(&cell.write(edit, self.styles)?);
        }
        Ok(())
    }

    /// The style that a new cell has from its row or column.
    fn style_of(&self, row: &Tag, column: u32) -> Option<String> {
        if row.get("customFormat").is_some_and(|value| value == "1" || value == "true") {
            return row.get("s").map(String::from);
        }
        let number = |tag: &Tag, name| tag.get(name).and_then(|text| text.parse::<u32>().ok());
        let has = |tag: &&Tag| {
            number(tag, "min").is_some_and(|min| min <= column + 1)
                && number(tag, "max").is_some_and(|max| max > column)
        };
        self.columns.iter().find(has)?.get("style").map(String::from)
    }
}

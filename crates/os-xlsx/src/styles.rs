//! Number formats. A cell only has the number of its style, and all styles are in one part. A cell with another
//! format gets a new style that is the same in everything else.

use std::collections::HashMap;

use crate::Refused;
use crate::book::{Book, relations};
use crate::package::broken;
use crate::xml::{self, Element, Tag, find_all};

pub struct Styles {
    /// The name of the part. `None` for a file without styles.
    part: Option<String>,
    xml: String,
    /// The number of styles in the file.
    count: usize,
    /// Those for cells that came to it.
    added: Vec<String>,
    /// The formats that came to it, with their numbers.
    formats: Vec<(usize, String)>,
    known: HashMap<(usize, String), usize>,
}

/// The formats that every Excel knows without a text for them.
const BUILT_IN: [(usize, &str); 8] = [
    (0, "General"),
    (1, "0"),
    (2, "0.00"),
    (3, "#,##0"),
    (4, "#,##0.00"),
    (9, "0%"),
    (10, "0.00%"),
    (49, "@"),
];
/// The first number for other formats.
const FIRST_OWN: usize = 164;
/// More than this Excel doesn't open.
const MAX_STYLES: usize = 64_000;

impl Styles {
    pub fn read(book: &mut Book) -> Result<Self, Refused> {
        let workbook = book.workbook.clone();
        let all = relations(&mut book.package, &workbook)?;
        let part = all.into_iter().find(|part| part.kind == "styles").and_then(|part| part.part);
        let xml = match &part {
            Some(part) => book.package.read(part)?,
            None => String::new(),
        };
        let count = if part.is_some() { cell_styles(&xml)?.1.len() } else { 0 };
        let known = HashMap::new();
        Ok(Self { part, xml, count, added: Vec::new(), formats: Vec::new(), known })
    }

    /// The number of a style like `old`, but with the number format `code`.
    pub fn with_format(&mut self, old: usize, code: &str) -> Result<usize, Refused> {
        let key = (old, code.to_string());
        if let Some(known) = self.known.get(&key) {
            return Ok(*known);
        }
        if code.is_empty() || code.len() > 255 {
            return Err(Refused::Content(format!("the format `{code}`")));
        }
        let format = self.format(code)?;
        let raw = match old.checked_sub(self.count) {
            Some(added) => self.added.get(added).cloned(),
            None => cell_styles(&self.xml)?.1.get(old).map(|style| style.raw.to_string()),
        };
        let raw = raw.ok_or_else(|| broken("a cell has a style that doesn't exist"))?;
        let new = xml::replace(&raw, "xf", |style| {
            let tag = style.tag.clone().with("numFmtId", format).with("applyNumberFormat", 1);
            Ok(Some(tag.around(style.inner)))
        })?;
        let number = self.count + self.added.len();
        if number >= MAX_STYLES {
            return Err(Refused::TooLarge);
        }
        self.added.push(new);
        self.known.insert(key, number);
        Ok(number)
    }

    /// The number of a format, which can be new.
    fn format(&mut self, code: &str) -> Result<usize, Refused> {
        if let Some((number, _)) = BUILT_IN.iter().find(|(_, known)| *known == code) {
            return Ok(*number);
        }
        if let Some((number, _)) = self.formats.iter().find(|(_, known)| known == code) {
            return Ok(*number);
        }
        let mut highest = FIRST_OWN - 1;
        for format in find_all(&self.xml, "numFmts")? {
            for format in find_all(format.inner, "numFmt")? {
                let number = format.tag.get("numFmtId").and_then(|number| number.parse().ok());
                let number = number.ok_or_else(|| broken("a format has no number"))?;
                if format.tag.get("formatCode") == Some(code) {
                    return Ok(number);
                }
                highest = highest.max(number);
            }
        }
        let number = highest + 1 + self.formats.len();
        self.formats.push((number, code.into()));
        Ok(number)
    }

    /// Writes the part with what came to it.
    pub fn finish(self, book: &mut Book) -> Result<(), Refused> {
        let (Some(part), false) = (self.part, self.added.is_empty()) else { return Ok(()) };
        let mut xml = xml::replace(&self.xml, "cellXfs", |styles| {
            let tag = styles.tag.clone().with("count", self.count + self.added.len());
            Ok(Some(tag.around(&format!("{}{}", styles.inner, self.added.concat()))))
        })?;
        if !self.formats.is_empty() {
            xml = with_formats(&xml, &self.formats)?;
        }
        book.package.write(&part, xml)
    }
}

fn with_formats(xml: &str, formats: &[(usize, String)]) -> Result<String, Refused> {
    let root = cell_styles(xml)?.0;
    let entry = |(number, code): &(usize, String)| {
        let tag = Tag::new(&root.sibling("numFmt"));
        tag.with("numFmtId", number).with("formatCode", code).around("")
    };
    let new: String = formats.iter().map(entry).collect();
    if find_all(xml, "numFmts")?.is_empty() {
        let tag = Tag::new(&root.sibling("numFmts")).with("count", formats.len());
        // It has to be the first of all.
        return xml::insert_after(xml, &[], &tag.around(&new));
    }
    xml::replace(xml, "numFmts", |old| {
        let count = find_all(old.inner, "numFmt")?.len() + formats.len();
        let tag = old.tag.clone().with("count", count);
        Ok(Some(tag.around(&format!("{}{new}", old.inner))))
    })
}

/// The list of styles for cells, and the styles in it.
fn cell_styles(xml: &str) -> Result<(Tag, Vec<Element<'_>>), Refused> {
    let list = find_all(xml, "cellXfs")?.into_iter().next();
    let list = list.ok_or_else(|| broken("it has no styles"))?;
    Ok((list.tag, find_all(list.inner, "xf")?))
}

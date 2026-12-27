//! The styles of cells. A cell only has the number of its style, and all styles are in one part. A cell with another
//! look gets a new style that is the same in everything else.

use std::collections::HashMap;

use crate::Refused;
use crate::book::{Book, relations};
use crate::broken;
use crate::looks::{self, BUILT_IN, Look, entries};
use crate::xml::{self, Element, Tag, find_all};

pub struct Styles {
    /// The name of the part. `None` for a file without styles.
    part: Option<String>,
    xml: String,
    /// The styles for cells, with those that came to it.
    styles: List,
    fonts: List,
    fills: List,
    /// The formats that came to it, with their numbers.
    formats: Vec<(usize, String)>,
    /// What the styles look like. Only read when a cell gets another look.
    looks: Vec<Look>,
    known: HashMap<(usize, Look), usize>,
}

/// A list in the part, such as `<fonts>`.
struct List {
    /// How many the file has.
    count: usize,
    all: Vec<String>,
}

/// The first number for other formats.
const FIRST_OWN: usize = 164;
/// More than this Excel doesn't open.
const MAX_STYLES: usize = 64_000;

impl List {
    fn of(xml: &str, list: &str, entry: &str) -> Result<Self, Refused> {
        let all = entries(xml, list, entry)?.into_iter().map(|entry| entry.raw.to_string());
        let all: Vec<String> = all.collect();
        Ok(Self { count: all.len(), all })
    }

    /// The number of an entry, which can be new.
    fn number_of(&mut self, entry: String) -> usize {
        // Those of the file can have the same words and still mean something else to Excel.
        let added = self.all[self.count..].iter().position(|added| *added == entry);
        added.map(|at| self.count + at).unwrap_or_else(|| {
            self.all.push(entry);
            self.all.len() - 1
        })
    }

    /// The part with what came to the list.
    fn written(&self, xml: &str, list: &str) -> Result<String, Refused> {
        let added = self.all[self.count..].concat();
        if added.is_empty() {
            return Ok(xml.into());
        }
        xml::replace(xml, list, |list| {
            let tag = list.tag.clone().with("count", self.all.len());
            Ok(Some(tag.around(&format!("{}{added}", list.inner))))
        })
    }
}

impl Styles {
    pub fn read(book: &mut Book) -> Result<Self, Refused> {
        let workbook = book.workbook.clone();
        let all = relations(&mut book.package, &workbook)?;
        let part = all.into_iter().find(|part| part.kind == "styles").and_then(|part| part.part);
        let xml = match &part {
            Some(part) => book.package.read(part)?,
            None => String::new(),
        };
        if part.is_some() && find_all(&xml, "cellXfs")?.is_empty() {
            return Err(broken("it has no styles"));
        }
        Ok(Self {
            styles: List::of(&xml, "cellXfs", "xf")?,
            fonts: List::of(&xml, "fonts", "font")?,
            fills: List::of(&xml, "fills", "fill")?,
            formats: Vec::new(),
            looks: looks::read_all(book)?,
            known: HashMap::new(),
            part,
            xml,
        })
    }

    /// The number of a style like `old`, but with another number format.
    pub fn with_format(&mut self, old: usize, code: &str) -> Result<usize, Refused> {
        let look = self.look(old)?;
        let is_usual = code.eq_ignore_ascii_case("general");
        self.with_look(old, &Look { format: (!is_usual).then(|| code.into()), ..look })
    }

    fn look(&self, style: usize) -> Result<Look, Refused> {
        let look = self.looks.get(style).cloned();
        look.ok_or_else(|| broken("a cell has a style that doesn't exist"))
    }

    /// The number of a style that looks like `new`, and has everything else from `old`.
    pub fn with_look(&mut self, old: usize, new: &Look) -> Result<usize, Refused> {
        let was = self.look(old)?;
        if was == *new {
            return Ok(old);
        }
        let key = (old, new.clone());
        if let Some(known) = self.known.get(&key) {
            return Ok(*known);
        }
        let mut raw = self.styles.all[old].clone();
        let mut set = |id: &str, apply: &str, number: usize| -> Result<(), Refused> {
            raw = xml::replace(&raw, "xf", |style| {
                let tag = style.tag.clone().with(id, number).with(apply, 1);
                Ok(Some(tag.around(style.inner)))
            })?;
            Ok(())
        };
        if was.format != new.format {
            let format = match &new.format {
                Some(code) => format_number(&self.xml, &mut self.formats, code)?,
                None => 0,
            };
            set("numFmtId", "applyNumberFormat", format)?;
        }
        let letters =
            |look: &Look| (look.bold, look.italic, look.underlined, look.struck, look.ink);
        if letters(&was) != letters(new) {
            let number = number_in(&self.styles.all[old], "fontId")?;
            let font = self.fonts.all.get(number).ok_or_else(|| broken("a font is missing"))?;
            let font = looks::font(&only(font, "font")?, &was, new)?;
            set("fontId", "applyFont", self.fonts.number_of(font))?;
        }
        if was.ground != new.ground {
            let like = only(&self.styles.all[old], "xf")?.tag;
            // The first one is always empty.
            let fill = new.ground.map(|color| self.fills.number_of(looks::fill(&like, color)));
            set("fillId", "applyFill", fill.unwrap_or(0))?;
        }
        if was.side != new.side {
            raw = looks::aligned(&only(&raw, "xf")?, new.side)?;
        }
        let number = self.styles.all.len();
        if number >= MAX_STYLES {
            return Err(Refused::TooLarge);
        }
        self.styles.all.push(raw);
        self.looks.push(new.clone());
        self.known.insert(key, number);
        Ok(number)
    }

    /// Writes the part with what came to it.
    pub fn finish(self, book: &mut Book) -> Result<(), Refused> {
        let is_new = self.styles.all.len() > self.styles.count;
        let (Some(part), true) = (self.part, is_new) else { return Ok(()) };
        let mut xml = self.styles.written(&self.xml, "cellXfs")?;
        xml = self.fonts.written(&xml, "fonts")?;
        xml = self.fills.written(&xml, "fills")?;
        if !self.formats.is_empty() {
            xml = with_formats(&xml, &self.formats)?;
        }
        Ok(book.package.write(&part, xml)?)
    }
}

/// The one element that `raw` is.
fn only<'x>(raw: &'x str, name: &str) -> Result<Element<'x>, Refused> {
    find_all(raw, name)?.into_iter().next().ok_or_else(|| broken("a style is broken"))
}

fn number_in(style: &str, name: &str) -> Result<usize, Refused> {
    let number = only(style, "xf")?.tag.get(name).map_or(Some(0), |number| number.parse().ok());
    number.ok_or_else(|| broken("a style has no number"))
}

/// The number of a format, which can be new.
fn format_number(
    xml: &str,
    added: &mut Vec<(usize, String)>,
    code: &str,
) -> Result<usize, Refused> {
    if code.is_empty() || code.len() > 255 {
        return Err(Refused::Content(format!("the format `{code}`")));
    }
    if let Some((number, _)) = added.iter().find(|(_, known)| known == code) {
        return Ok(*number);
    }
    let mut highest = FIRST_OWN - 1;
    let mut own = Vec::new();
    for format in entries(xml, "numFmts", "numFmt")? {
        let number = format.tag.get("numFmtId").and_then(|number| number.parse().ok());
        let number: usize = number.ok_or_else(|| broken("a format has no number"))?;
        if format.tag.get("formatCode") == Some(code) {
            return Ok(number);
        }
        own.push(number);
        highest = highest.max(number);
    }
    // A file can give the numbers of the usual ones to its own.
    let known = BUILT_IN.iter().find(|(number, known)| *known == code && !own.contains(number));
    if let Some((number, _)) = known {
        return Ok(*number);
    }
    let number = highest + 1 + added.len();
    added.push((number, code.into()));
    Ok(number)
}

fn with_formats(xml: &str, formats: &[(usize, String)]) -> Result<String, Refused> {
    let root = xml::root(xml)?;
    let entry = |(number, code): &(usize, String)| {
        let tag = Tag::new(&root.sibling("numFmt"));
        tag.with("numFmtId", number).with("formatCode", code).around("")
    };
    let new: String = formats.iter().map(entry).collect();
    if find_all(xml, "numFmts")?.is_empty() {
        let tag = Tag::new(&root.sibling("numFmts")).with("count", formats.len());
        // It has to be the first of all.
        return Ok(xml::insert_after(xml, &[], &tag.around(&new))?);
    }
    xml::replace(xml, "numFmts", |old| {
        let count = find_all(old.inner, "numFmt")?.len() + formats.len();
        let tag = old.tag.clone().with("count", count);
        Ok(Some(tag.around(&format!("{}{new}", old.inner))))
    })
}

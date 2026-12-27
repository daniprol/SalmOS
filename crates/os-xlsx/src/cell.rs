//! One cell as the file has it: reads it, and writes it with something else in it.

use crate::cells::{CellEdit, New};
use crate::package::broken;
use crate::place::Place;
use crate::styles::Styles;
use crate::typed;
use crate::xml::{self, Element, Kind, Pieces, Tag};
use crate::{Content, Refused};

/// A cell as the file has it.
pub struct Cell<'a> {
    pub at: Place,
    pub tag: Tag,
    /// Everything in it, as it is written.
    pub inner: &'a str,
    pub formula: Option<Element<'a>>,
    /// The words of its `<v>`, which can be the number of a shared text.
    pub value: Option<String>,
}

/// The most letters that Excel takes.
const MAX_TEXT: usize = 32_767;

/// Calls `see` for every cell of a sheet.
pub fn each<'a>(
    xml: &'a str,
    mut see: impl FnMut(Cell<'a>) -> Result<(), Refused>,
) -> Result<(), Refused> {
    let mut pieces = Pieces::new(xml);
    let mut next = Place::new(0, 0);
    while let Some(piece) = pieces.next()? {
        match piece.name() {
            "row" => next = Place::new(row_of(&Tag::read(&piece)?, next.row)?, 0),
            "c" => {
                let cell = Cell::read(pieces.element(&piece)?, next)?;
                next = Place::new(cell.at.row, cell.at.column + 1);
                see(cell)?;
            }
            _ => continue,
        }
        if let (Kind::Empty(_), "row") = (&piece.kind, piece.name()) {
            next.row += 1;
        }
    }
    Ok(())
}

/// The row that a tag is about. Without a number it is the `next` one.
pub fn row_of(tag: &Tag, next: u32) -> Result<u32, Refused> {
    match tag.get("r") {
        Some(row) => crate::place::parse_row(row).ok_or_else(|| broken("a row has no place")),
        None => Ok(next),
    }
}

impl<'a> Cell<'a> {
    pub fn read(element: Element<'a>, next: Place) -> Result<Self, Refused> {
        let at = match element.tag.get("r") {
            Some(at) => Place::parse(at).ok_or_else(|| broken("a cell has no place"))?,
            None => next,
        };
        let mut cell =
            Self { at, tag: element.tag, inner: element.inner, formula: None, value: None };
        let mut pieces = Pieces::new(element.inner);
        while let Some(piece) = pieces.next()? {
            match piece.name() {
                "f" if cell.formula.is_some() => return Err(broken("a cell has two formulas")),
                "f" => cell.formula = Some(pieces.element(&piece)?),
                "v" => cell.value = Some(xml::text(pieces.element(&piece)?.inner)?),
                "" => {}
                _ => {
                    pieces.element(&piece)?;
                }
            }
        }
        Ok(cell)
    }

    /// What the file says that it shows. A text from the list of shared texts is only a number here.
    pub fn result(&self) -> Option<Content> {
        let value = self.value.clone()?;
        Some(match self.tag.get("t") {
            Some("str" | "s") => Content::Text(value),
            Some("b") => Content::Bool(value.trim() == "1" || value.trim() == "true"),
            Some("e") => Content::Error(value),
            _ => Content::Number(value.trim().parse().ok()?),
        })
    }

    /// The cell after `edit`.
    pub fn write(mut self, edit: &CellEdit, styles: &mut Styles) -> Result<String, Refused> {
        if let Some(look) = &edit.look {
            let old = self.tag.get("s").and_then(|style| style.parse().ok()).unwrap_or(0);
            self.tag.set("s", styles.with_look(old, look)?);
        }
        if let Some(code) = &edit.format {
            let old = self.tag.get("s").and_then(|style| style.parse().ok()).unwrap_or(0);
            self.tag.set("s", styles.with_format(old, code)?);
        }
        let formula = self.formula.as_ref().map(|formula| formula.raw).unwrap_or_default();
        match &edit.new {
            // Only the format is new.
            None => Ok(self.tag.around(self.inner)),
            Some(New::Content(content)) => {
                self.tag.remove("cm");
                self.tag.remove("vm");
                fill(self.tag, "", Some(content))
            }
            Some(New::Result(result)) => {
                self.tag.remove("vm");
                fill(self.tag, formula, result.as_ref())
            }
        }
    }
}

/// The cell with `formula`, which is XML, and `content`.
fn fill(mut tag: Tag, formula: &str, content: Option<&Content>) -> Result<String, Refused> {
    tag.remove("t");
    let v = tag.sibling("v");
    let mut inner = formula.to_string();
    match content {
        None | Some(Content::Empty) => {}
        Some(Content::Number(number)) if !number.is_finite() => {
            return Err(Refused::Content("a number without an end".into()));
        }
        Some(Content::Number(number)) => inner += &format!("<{v}>{}</{v}>", number_text(*number)),
        Some(Content::Bool(is_true)) => {
            tag.set("t", "b");
            inner += &format!("<{v}>{}</{v}>", u8::from(*is_true));
        }
        Some(Content::Error(error)) => {
            tag.set("t", "e");
            inner += &format!("<{v}>{}</{v}>", xml::escaped(error));
        }
        Some(Content::Text(text)) if formula.is_empty() => {
            // In the cell itself, so that the list of shared texts stays as it is.
            tag.set("t", "inlineStr");
            let [is, t] = [tag.sibling("is"), tag.sibling("t")];
            let text = text_in_xml(text)?;
            inner = format!("<{is}><{t} xml:space=\"preserve\">{text}</{t}></{is}>");
        }
        Some(Content::Text(text)) => {
            tag.set("t", "str");
            inner += &format!("<{v}>{}</{v}>", text_in_xml(text)?);
        }
        Some(Content::Formula(formula)) => {
            let f = tag.sibling("f");
            inner = format!("<{f}>{}</{f}>", text_in_xml(&typed::for_file(formula)?)?);
        }
    }
    Ok(tag.around(&inner))
}

fn number_text(number: f64) -> String {
    let size = number.abs();
    if size != 0.0 && !(1e-5..1e15).contains(&size) {
        return format!("{number:E}");
    }
    number.to_string()
}

/// XML has no way to write most control characters. Excel writes `_x0007_` for them.
fn text_in_xml(text: &str) -> Result<String, Refused> {
    if text.encode_utf16().count() > MAX_TEXT {
        return Err(Refused::Content("a text of this length".into()));
    }
    let mut out = String::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        let rest = &text.as_bytes()[at..];
        let looks_written = rest.len() >= 7
            && rest.starts_with(b"_x")
            && rest[2..6].iter().all(u8::is_ascii_hexdigit)
            && rest[6] == b'_';
        match c {
            '_' if looks_written => out.push_str("_x005F_"),
            '\t' | '\n' => out.push(c),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => {
                out.push_str(&format!("_x{:04X}_", u32::from(c)));
            }
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    Ok(out)
}

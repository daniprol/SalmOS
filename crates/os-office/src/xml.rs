//! Reads a part piece by piece. Whoever changes a part copies the pieces that stay as they were written, so
//! that only what is meant to change does.

use std::borrow::Cow;

use quick_xml::Reader;
use quick_xml::escape::{escape, unescape};
use quick_xml::events::{BytesStart, Event};

use crate::{Unreadable, broken};

/// Goes through a part.
pub struct Pieces<'a> {
    xml: &'a str,
    reader: Reader<&'a [u8]>,
    /// Where the next piece begins.
    at: usize,
}

/// A tag, a text or something else, with everything as it is written.
pub struct Piece<'a> {
    pub raw: &'a str,
    pub kind: Kind<'a>,
}

pub enum Kind<'a> {
    Open(BytesStart<'a>),
    /// `<a/>`, which has no end.
    Empty(BytesStart<'a>),
    Close,
    /// The text between tags, or a part of it.
    Text,
    /// Comments and declarations.
    Other,
}

/// The start of an element, ready to be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Tag {
    /// With its prefix, such as `x14:sparkline`.
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub is_empty: bool,
}

/// An element with all that is in it.
pub struct Element<'a> {
    pub raw: &'a str,
    pub tag: Tag,
    /// What is between the start and the end.
    pub inner: &'a str,
}

impl<'a> Pieces<'a> {
    pub fn new(xml: &'a str) -> Self {
        let mut reader = Reader::from_str(xml);
        // Only for the inside of an element, whose end is not there.
        reader.config_mut().allow_unmatched_ends = false;
        Self { xml, reader, at: 0 }
    }

    pub fn read(&mut self) -> Result<Option<Piece<'a>>, Unreadable> {
        let kind = match self.reader.read_event().map_err(broken)? {
            Event::Eof => return Ok(None),
            Event::Start(tag) => Kind::Open(tag),
            Event::Empty(tag) => Kind::Empty(tag),
            Event::End(_) => Kind::Close,
            Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => Kind::Text,
            // It could define words that stand for gigabytes. Office never writes one.
            Event::DocType(_) => return Err(broken("it defines its own XML")),
            _ => Kind::Other,
        };
        let start = self.at;
        self.at = self.reader.buffer_position() as usize;
        // The reader gives `&quot;A1&quot;` in three pieces, but it is one text.
        while matches!(kind, Kind::Text) && self.is_in_text() {
            self.reader.read_event().map_err(broken)?;
            self.at = self.reader.buffer_position() as usize;
        }
        let raw = self.xml.get(start..self.at).ok_or_else(|| broken("a cut letter"))?;
        Ok(Some(Piece { raw, kind }))
    }

    fn is_in_text(&self) -> bool {
        let rest = self.xml.as_bytes().get(self.at..).unwrap_or_default();
        !rest.is_empty() && (rest[0] != b'<' || rest.starts_with(b"<![CDATA["))
    }

    /// The whole element that `piece` begins.
    pub fn element(&mut self, piece: &Piece<'a>) -> Result<Element<'a>, Unreadable> {
        let start = self.at - piece.raw.len();
        let (Kind::Open(tag) | Kind::Empty(tag)) = &piece.kind else {
            return Err(broken("an element was expected"));
        };
        let mut element = Element { raw: piece.raw, tag: Tag::read(piece)?, inner: "" };
        if matches!(piece.kind, Kind::Open(_)) {
            let inner = self.reader.read_to_end(tag.name()).map_err(broken)?;
            self.at = self.reader.buffer_position() as usize;
            element.raw = &self.xml[start..self.at];
            element.inner = &self.xml[inner.start as usize..inner.end as usize];
        }
        Ok(element)
    }
}

impl Piece<'_> {
    /// The name of the element that begins here, without its prefix.
    pub fn name(&self) -> &str {
        match &self.kind {
            Kind::Open(tag) | Kind::Empty(tag) => local(self.raw_name(tag)),
            _ => "",
        }
    }

    fn raw_name(&self, tag: &BytesStart) -> &str {
        self.raw.get(1..1 + tag.name().as_ref().len()).unwrap_or_default()
    }
}

impl Tag {
    pub fn new(name: &str) -> Self {
        Self { name: name.into(), attributes: Vec::new(), is_empty: true }
    }

    pub fn read(piece: &Piece) -> Result<Self, Unreadable> {
        let (tag, is_empty) = match &piece.kind {
            Kind::Open(tag) => (tag, false),
            Kind::Empty(tag) => (tag, true),
            _ => return Err(broken("a tag was expected")),
        };
        let mut attributes = Vec::new();
        for attribute in tag.attributes() {
            let attribute = attribute.map_err(broken)?;
            // Here a line break as it is means a space.
            let value = attribute.value.replace("\r\n", " ").replace(['\t', '\n', '\r'], " ");
            let value = unescape(&value).map_err(broken)?;
            attributes.push((attribute.key.as_ref().to_string(), value.into_owned()));
        }
        Ok(Self { name: tag.name().as_ref().to_string(), attributes, is_empty })
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }

    /// The id of a relationship, whatever prefix the file has for it.
    pub fn relation(&self) -> Option<&str> {
        let is_id = |key: &str| key.contains(':') && matches!(local(key), "id" | "relid");
        self.attributes.iter().find(|(key, _)| is_id(key)).map(|(_, value)| value.as_str())
    }

    pub fn with(mut self, name: &str, value: impl ToString) -> Self {
        self.set(name, value);
        self
    }

    pub fn set(&mut self, name: &str, value: impl ToString) {
        match self.attributes.iter_mut().find(|(key, _)| key == name) {
            Some((_, old)) => *old = value.to_string(),
            None => self.attributes.push((name.into(), value.to_string())),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.attributes.retain(|(key, _)| key != name);
    }

    /// `name` with the prefix of this element.
    pub fn sibling(&self, name: &str) -> String {
        match self.name.split_once(':') {
            Some((prefix, _)) => format!("{prefix}:{name}"),
            None => name.into(),
        }
    }

    pub fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (key, value) in &self.attributes {
            let value = escaped(value).replace('\t', "&#9;").replace('\n', "&#10;");
            out.push_str(&format!(" {key}=\"{value}\""));
        }
        out.push_str(if self.is_empty { "/>" } else { ">" });
    }

    /// The element with `inner` in it, which is XML.
    pub fn around(mut self, inner: &str) -> String {
        self.is_empty = inner.is_empty();
        let mut out = String::new();
        self.write(&mut out);
        if !self.is_empty {
            out.push_str(&format!("{inner}</{}>", self.name));
        }
        out
    }
}

/// The name without its prefix.
pub fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The words in a piece of XML without its tags.
pub fn text(xml: &str) -> Result<String, Unreadable> {
    if xml.contains('\r') {
        return text(&xml.replace("\r\n", "\n").replace('\r', "\n"));
    }
    if !xml.contains('<') {
        return Ok(unescape(xml).map_err(broken)?.into_owned());
    }
    let mut words = String::new();
    let mut pieces = Pieces::new(xml);
    while let Some(piece) = pieces.read()? {
        if !matches!(piece.kind, Kind::Text) {
            continue;
        }
        let mut rest = piece.raw;
        while let Some((before, cdata)) = rest.split_once("<![CDATA[") {
            words.push_str(&unescape(before).map_err(broken)?);
            let (inside, behind) = cdata.split_once("]]>").unwrap_or((cdata, ""));
            words.push_str(inside);
            rest = behind;
        }
        words.push_str(&unescape(rest).map_err(broken)?);
    }
    Ok(words)
}

pub fn escaped(text: &str) -> Cow<'_, str> {
    match escape(text) {
        text if text.contains('\r') => Cow::Owned(text.replace('\r', "&#13;")),
        text => text,
    }
}

/// The start of the element that has everything else in it.
pub fn root(xml: &str) -> Result<Tag, Unreadable> {
    let mut pieces = Pieces::new(xml);
    while let Some(piece) = pieces.read()? {
        if matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
            return Tag::read(&piece);
        }
    }
    Err(broken("a part is empty"))
}

/// All elements called `name`, at any depth.
pub fn find_all<'a>(xml: &'a str, name: &str) -> Result<Vec<Element<'a>>, Unreadable> {
    let mut found = Vec::new();
    let mut pieces = Pieces::new(xml);
    while let Some(piece) = pieces.read()? {
        if piece.name() == name {
            found.push(pieces.element(&piece)?);
        }
    }
    Ok(found)
}

/// Puts `new` into the root element, behind the last of its children that has one of the names in `before`.
/// Office wants the children in their order.
pub fn insert_after(xml: &str, before: &[&str], new: &str) -> Result<String, Unreadable> {
    let mut pieces = Pieces::new(xml);
    let mut place = None;
    let mut is_in_root = false;
    while let Some(piece) = pieces.read()? {
        if !matches!(piece.kind, Kind::Open(_) | Kind::Empty(_)) {
            continue;
        }
        if !is_in_root {
            is_in_root = true;
            place = Some(pieces.at);
            continue;
        }
        let is_before = before.contains(&piece.name());
        pieces.element(&piece)?;
        if is_before {
            place = Some(pieces.at);
        }
    }
    let (start, end) = xml.split_at(place.ok_or_else(|| broken("a part is empty"))?);
    Ok(format!("{start}{new}{end}"))
}

/// Changes every element called `name`. `change` gives the new XML of one, or nothing to leave it.
pub fn replace<E: From<Unreadable>>(
    xml: &str,
    name: &str,
    mut change: impl FnMut(&Element) -> Result<Option<String>, E>,
) -> Result<String, E> {
    let mut out = String::with_capacity(xml.len());
    let mut pieces = Pieces::new(xml);
    while let Some(piece) = pieces.read()? {
        if piece.name() != name {
            out.push_str(piece.raw);
            continue;
        }
        let element = pieces.element(&piece)?;
        match change(&element)? {
            Some(new) => out.push_str(&new),
            None => out.push_str(element.raw),
        }
    }
    Ok(out)
}

//! The parts of a Word file, and its text as lines.

use std::collections::{BTreeMap, HashMap};

use os_core::document::Comment;
use os_core::document::cells::{CELL, PARAGRAPH};
use os_core::document::lists::InList;
use os_core::document::looks::{CellLook, CellMark, Side};
use os_core::document::objects::Object;
use os_core::{Align, Line, LineKind, Mark, tr};
use os_office::package::Package;
use os_office::relations::relations;
use os_office::xml::{self, Kind, Pieces, Tag, find_all};
use os_office::{Unreadable, broken};

use crate::anchors::Places;
use crate::columns::{is_plain, name_columns, table_of};
use crate::comments::Comments;
use crate::flow::{BlockKind, Flow, Of};
use crate::numbering::Numbering;
use crate::paragraph::{Letter, Paragraph, Run};
use crate::props::{Props, attribute_of, child};
use crate::reading::Reader;
use crate::styles::{LOOKS, Styles};

/// In a cell, columns are so many of these units wide for each letter. A unit is a twentieth of a point.
const UNITS_IN_LETTER: u32 = 110;

pub struct Word<'a> {
    pub package: Package<'a>,
    /// The name of the part with the text, and its XML.
    pub part: String,
    pub xml: String,
    /// Where the text begins and ends in it.
    pub body: std::ops::Range<usize>,
    /// Before the names of elements, usually `w:`.
    pub prefix: String,
    pub styles: Styles,
    pub numbering: Numbering,
    pub read_only: Option<String>,
    /// Pictures and the like by their letter, each with its run.
    pub objects: HashMap<char, (Letter, Option<Run>)>,
    pub comments: Comments,
}

/// What the paragraphs read so far have to say to the next one.
struct Reading<'s> {
    reader: Reader<'s>,
    objects: HashMap<char, (Letter, Option<Run>)>,
    places: Places,
}

/// What a paragraph is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct About {
    pub kind: LineKind,
    pub list: InList,
    pub align: Align,
}

impl<'a> Word<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, Unreadable> {
        let mut package = Package::open(bytes)?;
        let main = relations(&mut package, "")?.into_iter().find(|it| it.kind == "officeDocument");
        let part = main.and_then(|it| it.part).ok_or_else(|| broken("it has no text"))?;
        let parts = relations(&mut package, &part)?;
        let mut other = |kind: &str| -> Result<String, Unreadable> {
            let part = parts.iter().find(|it| it.kind == kind).and_then(|it| it.part.clone());
            part.filter(|part| package.has(part))
                .map_or(Ok(String::new()), |part| package.read(&part))
        };
        let (styles, numbering, settings) =
            (other("styles")?, other("numbering")?, other("settings")?);
        let is_signed = package.names().iter().any(|name| name.starts_with("_xmlsignatures/"));
        let read_only = match is_protected(&settings)? {
            _ if is_signed => {
                Some(tr("It has a signature, which every change would break.").into())
            }
            true => Some(tr("Its author has protected it from changes.").into()),
            false => None,
        };
        let comments = Comments::read(&mut package, &part)?;
        let xml = package.read(&part)?;
        let root = xml::root(&xml)?;
        if xml::local(&root.name) != "document" {
            return Err(broken("it is no text"));
        }
        let body = body_of(&xml)?;
        let prefix = root.name.strip_suffix("document").unwrap_or_default().to_string();
        Ok(Word {
            styles: Styles::read(&styles, &prefix)?,
            numbering: Numbering::read(&numbering)?,
            package,
            part,
            xml,
            body,
            prefix,
            read_only,
            objects: HashMap::new(),
            comments,
        })
    }

    /// The text as lines. It also finds the pictures and the like.
    pub fn lines(&mut self) -> Result<Vec<Line>, Unreadable> {
        let styles = self.styles.clone();
        let body = &self.xml[self.body.clone()];
        let mut so_far = Reading {
            reader: Reader::new(&styles),
            objects: HashMap::new(),
            places: Places::new(body)?,
        };
        let mut lines = Vec::new();
        let flow = Flow::read(body, Of::Document)?;
        // The rows of each table: their lines, and whether each cell is one column.
        let mut tables: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
        for block in &flow.blocks {
            let mut line = match block.kind {
                BlockKind::Paragraph => self.line(block.raw, &mut so_far)?,
                BlockKind::Row => {
                    let cells = Flow::read(inner_of(block.raw)?, Of::Row)?;
                    if let Some(table) = table_of(&flow.containers, block.inside) {
                        let is_plain = is_plain(block.raw, &cells)?;
                        tables.entry(table).or_default().push((lines.len(), is_plain));
                    }
                    self.row(&cells, &mut so_far)?
                }
                _ => {
                    so_far.places.pass(block.raw)?;
                    continue;
                }
            };
            line.origin = Some(lines.len() as u64);
            lines.push(line);
        }
        tables.values().for_each(|rows| name_columns(&mut lines, rows));
        self.objects = so_far.objects;
        Ok(lines)
    }

    fn line(&self, raw: &str, so_far: &mut Reading) -> Result<Line, Unreadable> {
        let paragraph =
            so_far.reader.read(raw, |props| about(&self.styles, &self.numbering, props).kind)?;
        for letter in paragraph.letters().filter(|letter| Object::of(letter.letter).is_some()) {
            let run = letter.run.map(|run| paragraph.runs[run].clone());
            so_far.objects.insert(letter.letter, (letter.clone(), run));
        }
        let About { kind, list, align } = about(&self.styles, &self.numbering, &paragraph.props);
        Ok(Line {
            text: paragraph.letters().map(|letter| letter.letter).collect(),
            marks: marks_of(&paragraph),
            comments: so_far.places.read(&paragraph, &self.comments),
            kind,
            list,
            align,
            ..Line::default()
        })
    }

    /// A row of a table: its cells with a sign between them, and in each cell its paragraphs with another one.
    fn row(&self, cells: &Flow, so_far: &mut Reading) -> Result<Line, Unreadable> {
        let mut row = Line { kind: LineKind::Row, ..Line::default() };
        let cells = cells.blocks.iter().filter(|block| block.kind == BlockKind::Cell);
        for (at, cell) in cells.enumerate() {
            let inner = inner_of(cell.raw)?;
            let mut side = None;
            if at > 0 {
                row.text.push(CELL);
            }
            let flow = Flow::read(inner, Of::Cell)?;
            let blocks = flow.blocks.iter().filter(|block| block.kind != BlockKind::Hidden);
            for (index, block) in blocks.enumerate() {
                let line = match block.kind {
                    BlockKind::Table => {
                        let letter = so_far.reader.table(block.raw);
                        let text = String::from(letter.letter);
                        so_far.objects.insert(letter.letter, (letter, None));
                        Line { text, ..Line::default() }
                    }
                    _ => self.line(block.raw, so_far)?,
                };
                if index > 0 {
                    row.text.push(PARAGRAPH);
                }
                side = side.or(side_of(line.align));
                let marks = line.marks;
                let start = row.letters();
                row.text.push_str(&line.text);
                let moved = marks.into_iter().map(|it| Mark {
                    from: it.from + start,
                    to: it.to + start,
                    ..it
                });
                row.marks.extend(moved);
                let comments = line.comments.into_iter();
                row.comments.extend(comments.map(|it| Comment {
                    from: it.from + start,
                    to: it.to + start,
                    ..it
                }));
            }
            let mut add = |look| row.cells.push(CellMark { from: at, to: at + 1, look });
            if let Some(width) = width_of(inner)? {
                add(CellLook::Width(width));
            }
            side.map(CellLook::Side).into_iter().for_each(add);
        }
        Ok(row)
    }
}

/// What a paragraph with these properties is.
pub fn about(styles: &Styles, numbering: &Numbering, props: &Props) -> About {
    let kind = styles.kind(props);
    let align = styles.align(props);
    let list = styles.list(props);
    let Some((level, list)) = list.and_then(|(id, level)| Some((level, numbering.at(id, level)?)))
    else {
        return About { kind, align, ..About::default() };
    };
    let kind = match (kind, list.kind) {
        (LineKind::Heading(_), _) | (_, LineKind::Plain) => kind,
        (_, kind) => kind,
    };
    About { kind, align, list: InList { id: list.id, level, label: list.label, start: list.start } }
}

/// What is between the start and the end of an element.
pub fn inner_of(raw: &str) -> Result<&str, Unreadable> {
    let mut pieces = Pieces::new(raw);
    let piece = pieces.read()?.ok_or_else(|| broken("an element is missing"))?;
    Ok(pieces.element(&piece)?.inner)
}

fn marks_of(paragraph: &Paragraph) -> Vec<Mark> {
    let mut marks: Vec<Mark> = Vec::new();
    for (at, look) in LOOKS.iter().enumerate() {
        let start = marks.len();
        for (index, letter) in paragraph.letters().enumerate() {
            if !paragraph.looks_of(letter)[at] {
                continue;
            }
            match marks[start..].last_mut().filter(|mark| mark.to == index) {
                Some(mark) => mark.to = index + 1,
                None => marks.push(Mark { from: index, to: index + 1, look: *look }),
            }
        }
    }
    marks.sort_by_key(|mark| (mark.from, mark.to));
    marks
}

fn side_of(align: Align) -> Option<Side> {
    match align {
        Align::Center => Some(Side::Center),
        Align::End => Some(Side::Right),
        Align::Start | Align::Both => None,
    }
}

fn width_of(cell: &str) -> Result<Option<u32>, Unreadable> {
    let Some(props) = child(cell, "tcPr")? else { return Ok(None) };
    let Some(width) = child(props.inner, "tcW")? else { return Ok(None) };
    let is_exact = attribute_of(&width.tag, "type").is_none_or(|kind| kind == "dxa");
    let units = attribute_of(&width.tag, "w").and_then(|units| units.parse::<u32>().ok());
    Ok(units.filter(|units| is_exact && *units > 0).map(|units| (units / UNITS_IN_LETTER).max(1)))
}

/// Where the text is in its part.
fn body_of(xml: &str) -> Result<std::ops::Range<usize>, Unreadable> {
    let mut pieces = Pieces::new(xml);
    let mut at = 0;
    while let Some(piece) = pieces.read()? {
        if piece.name() != "body" {
            at += piece.raw.len();
            continue;
        }
        let is_empty = matches!(piece.kind, Kind::Empty(_));
        let element = pieces.element(&piece)?;
        if is_empty {
            return Err(broken("it has no text"));
        }
        let start = at + piece.raw.len();
        return Ok(start..start + element.inner.len());
    }
    Err(broken("it has no text"))
}

fn is_protected(settings: &str) -> Result<bool, Unreadable> {
    let found = find_all(settings, "documentProtection")?;
    let is_on = |tag: &Tag| {
        let has = |name: &str, values: &[&str]| {
            attribute_of(tag, name).is_some_and(|value| values.contains(&value))
        };
        has("enforcement", &["1", "true", "on"]) && !has("edit", &["none"])
    };
    Ok(found.iter().any(|it| is_on(&it.tag)))
}

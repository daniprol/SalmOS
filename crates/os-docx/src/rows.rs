//! The rows of tables. A row is one line: its cells with [`CELL`] between them, and in a cell its paragraphs with
//! [`PARAGRAPH`]. Cells that nobody changed are copied as they are.

use os_core::document::cells::{CELL, PARAGRAPH};
use os_core::{Line, Mark};
use os_office::xml::Tag;

use crate::Refused;
use crate::comparing::has_same_letters;
use crate::flow::{Block, BlockKind, Flow, Of, offset};
use crate::layout::put_together;
use crate::maker::{Maker, Sample};
use crate::paragraph::Paragraph;
use crate::props::{Props, child};
use crate::styles::with_prefix;
use crate::word::inner_of;

/// The width of a usual page without its edges, in twentieths of a point.
const PAGE: usize = 9000;

/// Whether a letter only says where a cell or a paragraph in it ends.
pub fn is_sign(letter: char) -> bool {
    matches!(letter, CELL | PARAGRAPH)
}

pub fn cells_in(line: &Line) -> usize {
    line.text.matches(CELL).count() + 1
}

/// The parts of a line between these signs, with their marks.
fn split(line: &Line, sign: char) -> Vec<Line> {
    let mut start = 0;
    let part = |text: &str| {
        let end = start + text.chars().count();
        let cut = |mark: &Mark| Mark {
            from: mark.from.clamp(start, end) - start,
            to: mark.to.clamp(start, end) - start,
            ..*mark
        };
        let marks = line.marks.iter().map(cut).filter(|mark| mark.from < mark.to).collect();
        start = end + 1;
        Line { marks, ..Line::from(text) }
    };
    line.text.split(sign).map(part).collect()
}

/// The paragraphs of a block that is a line, also those in the cells of a row.
pub fn paragraphs(maker: &Maker, block: &Block, old: &Line) -> Result<Vec<Paragraph>, Refused> {
    match block.kind {
        BlockKind::Paragraph => Ok(vec![maker.read(block.raw, &old.text)?]),
        BlockKind::Row => {
            let mut all = Vec::new();
            for (cell, text) in cells_of(block.raw)?.into_iter().zip(split(old, CELL)) {
                let flow = Flow::read(inner_of(cell)?, Of::Cell)?;
                let blocks = flow.blocks.iter().filter(|block| block.kind != BlockKind::Hidden);
                for (block, text) in blocks.zip(split(&text, PARAGRAPH)) {
                    all.extend(paragraphs(maker, block, &text)?);
                }
            }
            Ok(all)
        }
        _ => Ok(Vec::new()),
    }
}

fn cells_of(row: &str) -> Result<Vec<&str>, Refused> {
    let flow = Flow::read(inner_of(row)?, Of::Row)?;
    let cells = flow.blocks.iter().filter(|block| block.kind == BlockKind::Cell);
    Ok(cells.map(|block| block.raw).collect())
}

/// The XML of a row of the file with other words in it.
pub fn change(maker: &mut Maker, raw: &str, old: &Line, new: &Line) -> Result<String, Refused> {
    let (old_cells, new_cells) = (split(old, CELL), split(new, CELL));
    if old_cells.len() != new_cells.len() {
        return Err(Refused::Cells);
    }
    let mut xml = String::new();
    let mut done = 0;
    for ((cell, old), new) in cells_of(raw)?.into_iter().zip(&old_cells).zip(&new_cells) {
        if has_same_letters(old, new) {
            continue;
        }
        let inner = inner_of(cell)?;
        let start = offset(raw, inner);
        xml.push_str(&raw[done..start]);
        xml.push_str(&change_cell(maker, inner, old, new)?);
        done = start + inner.len();
    }
    xml.push_str(&raw[done..]);
    Ok(xml)
}

fn change_cell(maker: &mut Maker, inner: &str, old: &Line, new: &Line) -> Result<String, Refused> {
    let flow = Flow::read(inner, Of::Cell)?;
    let mut old_lines = split(old, PARAGRAPH);
    let blocks = flow.blocks.iter().filter(|block| block.kind != BlockKind::Hidden);
    for (block, line) in blocks.zip(&mut old_lines) {
        if block.kind == BlockKind::Paragraph {
            let about = maker.about(&maker.read(block.raw, &line.text)?.props);
            (line.kind, line.list, line.align) = (about.kind, about.list, about.align);
        }
    }
    let mut new_lines = split(new, PARAGRAPH);
    let is_same = |(old, new): &(&Line, &Line)| has_same_letters(old, new);
    let before = old_lines.iter().zip(&new_lines).take_while(is_same).count();
    let rest = old_lines[before..].iter().rev().zip(new_lines[before..].iter().rev());
    let after = rest.take_while(is_same).count();
    let (old_end, new_end) = (old_lines.len() - after, new_lines.len() - after);
    let mut above = Line::default();
    for (index, line) in new_lines.iter_mut().enumerate() {
        let from = match index {
            index if index >= new_end => Some(old_end + index - new_end),
            index if index < old_end => Some(index),
            _ => None,
        };
        // Each has the kind, the list and the side that it had, or those of the one above.
        let like = from.map_or(&above, |from| &old_lines[from]);
        (line.kind, line.list, line.align) = (like.kind, like.list.clone(), like.align);
        line.origin = from.map(|from| from as u64);
        above = line.clone();
    }
    put_together(maker, &flow, &old_lines, &new_lines)
}

/// The XML of a new row. `like` is a row of the file with as many cells.
pub fn new(maker: &mut Maker, like: Option<&str>, line: &Line) -> Result<String, Refused> {
    let cells = split(line, CELL);
    let p = maker.prefix.clone();
    let mut xml = format!("<{p}tr>");
    if let Some(like) = like {
        xml.push_str(&props_of(
            inner_of(like)?,
            "trPr",
            &["tblHeader", "ins", "del", "trPrChange"],
            &p,
        )?);
    }
    let like = like.map(cells_of).transpose()?.unwrap_or_default();
    let width = format!(r#"<w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr>"#, PAGE / cells.len());
    for (at, cell) in cells.iter().enumerate() {
        let like = like.get(at).map(|cell| inner_of(cell)).transpose()?;
        let mut sample = Sample::default();
        xml.push_str(&format!("<{p}tc>"));
        match like {
            Some(like) => {
                let not_for_others = &["vMerge", "hMerge", "cellIns", "cellDel", "tcPrChange"];
                xml.push_str(&props_of(like, "tcPr", not_for_others, &p)?);
                if let Some(paragraph) = child(like, "p")? {
                    sample = maker.sample_of(&maker.read(paragraph.raw, "")?)?;
                }
            }
            None => xml.push_str(&with_prefix(&width, &p)),
        }
        let about = sample.props.as_ref().map(|props| maker.about(props)).unwrap_or_default();
        for mut line in split(cell, PARAGRAPH) {
            (line.kind, line.list, line.align) = (about.kind, about.list.clone(), about.align);
            xml.push_str(&maker.new_paragraph(&line, sample.clone())?.to_xml(&p));
        }
        xml.push_str(&format!("</{p}tc>"));
    }
    Ok(xml + &format!("</{p}tr>"))
}

/// The properties at the start of a row or a cell, without some of them.
fn props_of(inner: &str, name: &str, without: &[&str], prefix: &str) -> Result<String, Refused> {
    let Some(found) = child(inner, name)? else { return Ok(String::new()) };
    let mut props = Props::read(&[], found.inner)?;
    props.remove(without);
    Ok(props.to_xml(&format!("{prefix}{name}")))
}

/// The start and the end of a new table.
pub fn table(cells: usize, prefix: &str) -> (String, String) {
    let line = |side: &str| {
        let line = Tag::new(&format!("w:{side}")).with("w:val", "single").with("w:sz", 4);
        line.with("w:space", 0).with("w:color", "auto").around("")
    };
    let lines: String = ["top", "left", "bottom", "right", "insideH", "insideV"].map(line).concat();
    let columns = format!(r#"<w:gridCol w:w="{}"/>"#, PAGE / cells).repeat(cells);
    let open = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders>{lines}</w:tblBorders></w:tblPr><w:tblGrid>{columns}</w:tblGrid>"#
    );
    (with_prefix(&open, prefix), format!("</{prefix}tbl>"))
}

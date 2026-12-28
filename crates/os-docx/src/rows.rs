//! The rows of tables. A row is one line: its cells with [`CELL`] between them, and in a cell its paragraphs with
//! [`PARAGRAPH`]. Cells that nobody changed are copied as they are.

use os_core::diff::{old_index, same_ends};
use os_core::document::Comment;
use os_core::document::cells::{CELL, PARAGRAPH};
use os_core::{Line, Mark};
use os_office::xml::{Kind, Pieces, Tag};

use crate::Refused;
use crate::columns::{Changed, origins, scaled_cell};
use crate::comparing::has_same_letters;
use crate::flow::{Block, BlockKind, Flow, Of, offset};
use crate::layout::put_together;
use crate::maker::{Maker, Sample};
use crate::paragraph::{Item, Paragraph};
use crate::props::{Props, child};
use crate::styles::with_prefix;
use crate::tidying::tidy;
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

/// The parts of a line between these signs, with their marks and the comments that end there.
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
        let here = line.comments.iter().filter(|it| (start..=end).contains(&it.to));
        let comments = here.map(|it| Comment {
            from: it.from.max(start) - start,
            to: it.to - start,
            ..it.clone()
        });
        let comments = comments.collect();
        start = end + 1;
        Line { marks, comments, ..Line::from(text) }
    };
    line.text.split(sign).map(part).collect()
}

/// The paragraphs of a block that is a line, also those in the cells of a row. What is between them is in a paragraph
/// without letters.
pub fn paragraphs(maker: &Maker, block: &Block, old: &Line) -> Result<Vec<Paragraph>, Refused> {
    let (of, sign) = match block.kind {
        BlockKind::Paragraph => return Ok(vec![maker.read(block.raw, &old.text)?]),
        BlockKind::Row => (Of::Row, CELL),
        BlockKind::Cell => (Of::Cell, PARAGRAPH),
        BlockKind::Hidden => return between(maker, block.raw),
        BlockKind::Table => return Ok(Vec::new()),
    };
    let mut lines = split(old, sign).into_iter();
    let mut all = Vec::new();
    for block in &Flow::read(inner_of(block.raw)?, of)?.blocks {
        let is_hidden = block.kind == BlockKind::Hidden;
        let line = if is_hidden { None } else { lines.next() };
        all.extend(paragraphs(maker, block, &line.unwrap_or_default())?);
    }
    Ok(all)
}

/// Something hidden, such as the end of a bookmark. The properties of a row or a cell go with it.
fn between(maker: &Maker, raw: &str) -> Result<Vec<Paragraph>, Refused> {
    let mut pieces = Pieces::new(raw);
    let is_mark = pieces.read()?.is_some_and(|piece| {
        let name = piece.name();
        matches!(piece.kind, Kind::Empty(_) | Kind::Open(_))
            && (name.ends_with("Start") || name.ends_with("End"))
    });
    if !is_mark {
        return Ok(Vec::new());
    }
    let p = &maker.prefix;
    Ok(vec![maker.read(&format!("<{p}p>{raw}</{p}p>"), "")?])
}

fn cells_of(row: &str) -> Result<Vec<&str>, Refused> {
    let flow = Flow::read(inner_of(row)?, Of::Row)?;
    let cells = flow.blocks.iter().filter(|block| block.kind == BlockKind::Cell);
    Ok(cells.map(|block| block.raw).collect())
}

/// The XML of a row of the file with other words in it. `columns` when those of its table are others.
pub fn change(
    maker: &mut Maker,
    raw: &str,
    old: &Line,
    new: &Line,
    columns: Option<&Changed>,
) -> Result<String, Refused> {
    let scale = columns.map_or(1.0, |columns| columns.scale);
    let inner = inner_of(raw)?;
    let flow = Flow::read(inner, Of::Row)?;
    let old_cells = split(old, CELL);
    let new_cells = split(new, CELL);
    let origins = origins(old, new)?.unwrap_or((0..new_cells.len()).map(Some).collect());
    let all = cells_of(raw)?;
    let mut stays: Vec<Option<&Line>> = vec![None; all.len()];
    // New cells come before the first cell of the file, or behind one.
    let mut come = vec![String::new(); all.len() + 1];
    let first = origins.iter().flatten().next().copied().unwrap_or(0);
    let mut last = None;
    for (origin, line) in origins.iter().zip(&new_cells) {
        if let Some(stays) = origin.and_then(|at| stays.get_mut(at)) {
            *stays = Some(line);
            last = *origin;
            continue;
        }
        let like = all.get(last.unwrap_or(first)).copied();
        let place = last.map_or(0, |last| last + 1);
        come[place] += &new_cell(maker, like, line, scale, new_cells.len())?;
    }
    let mut xml = String::from(&raw[..offset(raw, inner)]);
    let mut done = 0;
    let mut cells = 0;
    for block in &flow.blocks {
        // What is around cells is not in the blocks.
        let start = offset(inner, block.raw);
        xml.push_str(&inner[done..start]);
        done = start + block.raw.len();
        if block.kind != BlockKind::Cell {
            xml.push_str(block.raw);
            continue;
        }
        let at = cells;
        cells += 1;
        if at == 0 {
            xml.push_str(&come[0]);
        }
        match stays[at] {
            Some(line) => {
                let cell = scaled_cell(block.raw, scale)?;
                xml.push_str(&change_cell(maker, &cell, &old_cells[at], line)?);
            }
            None => xml.push_str(&left_of(maker, block, &old_cells[at])?),
        }
        xml.push_str(&come[at + 1]);
    }
    xml.push_str(&raw[offset(raw, inner) + done..]);
    Ok(xml)
}

/// What stays of a cell that is gone: the half of a bookmark or a comment whose other half is somewhere else.
fn left_of(maker: &Maker, cell: &Block, old: &Line) -> Result<String, Refused> {
    let paragraphs = paragraphs(maker, cell, old)?;
    let items = paragraphs.into_iter().flat_map(|paragraph| paragraph.items);
    let mut left = String::new();
    for item in tidy(items.filter(|item| item.letter().is_none()).collect()) {
        match item {
            Item::Hidden { raw, run: None, .. } => left.push_str(&raw),
            _ => return Err(Refused::Lost("something in a cell".into())),
        }
    }
    Ok(left)
}

fn change_cell(maker: &mut Maker, raw: &str, old: &Line, new: &Line) -> Result<String, Refused> {
    if has_same_letters(old, new) {
        return Ok(raw.into());
    }
    let inner = inner_of(raw)?;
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
    let (_, after) = same_ends(&old_lines, &new_lines, has_same_letters);
    let (old_end, new_end) = (old_lines.len() - after, new_lines.len() - after);
    let mut above = Line::default();
    for (index, line) in new_lines.iter_mut().enumerate() {
        let from = old_index(index, old_end, new_end);
        // Each has the kind, the list and the side that it had, or those of the one above.
        let like = from.map_or(&above, |from| &old_lines[from]);
        (line.kind, line.list, line.align) = (like.kind, like.list.clone(), like.align);
        line.origin = from.map(|from| from as u64);
        above = line.clone();
    }
    let text = put_together(maker, &flow, &old_lines, &new_lines)?;
    let start = offset(raw, inner);
    Ok([&raw[..start], &text, &raw[start + inner.len()..]].concat())
}

/// The XML of a new row. `like` is a row of the file with as many cells, or with those that `columns` is about.
pub fn new(
    maker: &mut Maker,
    like: Option<&str>,
    line: &Line,
    columns: Option<&Changed>,
) -> Result<String, Refused> {
    let cells = split(line, CELL);
    let p = maker.prefix.clone();
    let mut xml = format!("<{p}tr>");
    if let Some(like) = like {
        let not_for_others = &["tblHeader", "ins", "del", "trPrChange"];
        xml.push_str(&props_of(inner_of(like)?, "trPr", not_for_others, &p)?);
    }
    let like = like.map(cells_of).transpose()?.unwrap_or_default();
    let scale = columns.map_or(1.0, |columns| columns.scale);
    for (at, cell) in cells.iter().enumerate() {
        let at = columns.map_or(Some(at), |columns| columns.like.get(at).copied());
        let like = at.and_then(|at| like.get(at)).copied();
        xml.push_str(&new_cell(maker, like, cell, scale, cells.len())?);
    }
    Ok(xml + &format!("</{p}tr>"))
}

/// The XML of a new cell, one of `count` in its row. `like` is the one that it looks like.
fn new_cell(
    maker: &mut Maker,
    like: Option<&str>,
    cell: &Line,
    scale: f64,
    count: usize,
) -> Result<String, Refused> {
    let p = maker.prefix.clone();
    let mut sample = Sample::default();
    let props = match like {
        Some(like) => {
            let like = scaled_cell(like, scale)?;
            let inner = inner_of(&like)?;
            if let Some(paragraph) = child(inner, "p")? {
                sample = maker.sample_of(&maker.read(paragraph.raw, "")?)?;
            }
            let not_for_others = &["vMerge", "hMerge", "cellIns", "cellDel", "tcPrChange"];
            props_of(inner, "tcPr", not_for_others, &p)?
        }
        None => {
            let width = format!(r#"<w:tcPr><w:tcW w:w="{}" w:type="dxa"/></w:tcPr>"#, PAGE / count);
            with_prefix(&width, &p)
        }
    };
    let mut xml = format!("<{p}tc>{props}");
    let about = sample.props.as_ref().map(|props| maker.about(props)).unwrap_or_default();
    for mut line in split(cell, PARAGRAPH) {
        (line.kind, line.list, line.align) = (about.kind, about.list.clone(), about.align);
        xml.push_str(&maker.new_paragraph(&line, sample.clone())?.to_xml(&p));
    }
    Ok(xml + &format!("</{p}tc>"))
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

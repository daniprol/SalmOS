//! A document as a PDF: the page of the screen with the letters and the sizes of paper. Its text can be
//! selected and searched, its links work, and its titles are its contents.
//!
//! - this file: the paper and its letters.
//! - [`pages`]: which rows go on which page.
//! - [`pen`]: what is on a page, and [`picture`] for its pictures.

mod pages;
mod pen;
mod picture;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use krilla::Document;
use krilla::destination::XyzDestination;
use krilla::geom::Point;
use krilla::metadata::Metadata;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use os_core::document::objects::Object;
use os_core::{LineKind, MarkLook, OsError, Printer, Seen, tr};
use os_look::Theme;
use os_look::skin::Rgba;
use os_look::text::{Face, font};

use self::pen::Pen;
use super::layout::DocumentRow;
use super::rect::px;

/// How long a pixel of the layout is on paper: there are 96 in an inch, and 72 points.
const POINTS: f32 = 0.75;
/// The space around the text, in points.
const MARGIN: f32 = 71.0;

/// The size of the paper in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    /// `locale` is that of the computer, such as `en-US`.
    pub fn usual_in(locale: &str) -> Self {
        let region = locale.split(['-', '_', '.']).nth(1).unwrap_or_default();
        let uses_letter = ["US", "CA", "MX", "CO", "CL", "VE", "PH", "PR"];
        if uses_letter.contains(&region) { Paper::Letter } else { Paper::A4 }
    }

    fn size(self) -> (f32, f32) {
        match self {
            Paper::A4 => (595.28, 841.89),
            Paper::Letter => (612.0, 792.0),
        }
    }
}

pub fn connect(paper: Paper) -> Printer {
    Arc::new(move |seen| print(seen, paper))
}

/// Black letters on white, whatever theme the screen has.
fn theme() -> Theme {
    let usual = os_look::theme::all().into_iter().find(|theme| theme.id == "shadcn");
    let ink = |r, g, b| Rgba(r, g, b, 255);
    Theme {
        body: font(Face::Inter, 14.0),
        strong: font(Face::InterSemi, 14.0),
        heading: font(Face::InterSemi, 16.0),
        mono: font(Face::JetBrains, 12.5),
        small: font(Face::Inter, 12.0),
        line_h: 19.0,
        text: ink(0x18, 0x18, 0x1b),
        dim: ink(0x69, 0x69, 0x72),
        link: ink(0x1d, 0x4e, 0xd8),
        line: ink(0xd4, 0xd4, 0xd8),
        ..usual.unwrap_or_else(|| os_look::theme::all().remove(0))
    }
}

pub fn print(seen: &Seen, paper: Paper) -> Result<Vec<u8>, OsError> {
    let failed = || OsError::File(tr("the PDF could not be made").into());
    let theme = theme();
    let (width, height) = paper.size();
    let (w, h) = ((width - MARGIN * 2.0) / POINTS, (height - MARGIN * 2.0) / POINTS);
    let pages = pages::pages(seen, &theme, px(w), px(h));
    let mut document = Document::new();
    let mut pen = Pen::new(&theme, seen, px(h) + 1);
    for (number, rows) in pages.iter().enumerate() {
        let settings = PageSettings::from_wh(width, height).ok_or_else(failed)?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        let mut links = Vec::new();
        for row in rows {
            links.extend(pen.row(&mut surface, row, w));
        }
        if pages.len() > 1 {
            pen.number(&mut surface, &format!("{}", number + 1), width, height - MARGIN / 2.0);
        }
        surface.finish();
        links.into_iter().for_each(|link| page.add_annotation(link));
        page.finish();
    }
    let titles = titles(seen, &pages);
    let title = titles.first().map(|(_, text, _)| text.clone());
    document.set_metadata(title.into_iter().fold(Metadata::new(), Metadata::title));
    document.set_outline(outline(&titles));
    document.finish().map_err(|_| failed())
}

/// The level, the text and the place of each title.
fn titles(seen: &Seen, pages: &[Vec<DocumentRow>]) -> Vec<(u8, String, XyzDestination)> {
    let mut titles = Vec::new();
    for (number, rows) in pages.iter().enumerate() {
        for row in rows.iter().filter(|row| row.range.start == 0) {
            let LineKind::Heading(level) = seen.kind(row.line) else { continue };
            let Some(letters) = &row.letters else { continue };
            let place = Point::from_xy(MARGIN, MARGIN + row.rect.y as f32 * POINTS);
            // The PDF names a picture in a title by its place, and here it has none.
            let is_text = |letter: &char| Object::of(*letter).is_none();
            let words: String = letters.text.chars().filter(is_text).collect();
            let text = [seen.number(row.line), words.trim()].join(" ").trim().to_string();
            titles.push((level, text, XyzDestination::new(number, place)));
        }
    }
    titles
}

fn outline(titles: &[(u8, String, XyzDestination)]) -> Outline {
    let mut outline = Outline::new();
    nodes(titles).into_iter().for_each(|node| outline.push_child(node));
    outline
}

/// Each title has the smaller ones after it.
fn nodes(titles: &[(u8, String, XyzDestination)]) -> Vec<OutlineNode> {
    let mut nodes = Vec::new();
    let mut rest = titles;
    while let Some(((level, text, place), after)) = rest.split_first() {
        let below = after.iter().take_while(|(it, _, _)| it > level).count();
        let mut node = OutlineNode::new(text.clone(), place.clone());
        // Titles have six levels, so this can't go deep.
        self::nodes(&after[..below]).into_iter().for_each(|child| node.push_child(child));
        nodes.push(node);
        rest = &after[below..];
    }
    nodes
}

/// Where the link of a word leads: to the address in its line, or to itself.
fn address(text: &str, looks: &[MarkLook], line: &str, to: usize) -> Option<String> {
    if !looks.contains(&MarkLook::Link) {
        return None;
    }
    let after: String = line.chars().skip(to).collect();
    let address = match after.strip_prefix("](") {
        Some(rest) => rest.split([')', ' ']).next()?.to_string(),
        None => text.trim().to_string(),
    };
    let is_web = ["https://", "http://", "mailto:"].iter().any(|start| address.starts_with(start));
    is_web.then_some(address)
}

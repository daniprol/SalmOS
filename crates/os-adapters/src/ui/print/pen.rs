//! Draws the rows of a page: letters with their looks, and what a page has beside lists, quotes and code.

use std::collections::HashMap;
use std::ops::Range;

use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::paint::Fill;
use krilla::surface::Surface;
use krilla::text::{Font as Embedded, GlyphId, KrillaGlyph};
use os_core::{LineKind, MarkLook, Seen};
use os_look::Theme;
use os_look::skin::Rgba;
use os_look::text::{self, Font, Source, shape};

use super::pages::beside;
use super::picture::image_of;
use super::{MARGIN, POINTS, address};
use crate::ui::draw::{edges, ink_of};
use crate::ui::font::text_width;
use crate::ui::layout::DocumentRow;
use crate::ui::layout::document::after_number;
use crate::ui::rect::Rect as DrawnAt;

/// How far letters lean: about 11 degrees, as on the screen.
const LEAN: f32 = 0.2;

pub struct Pen<'a> {
    theme: &'a Theme,
    seen: &'a Seen,
    /// The height of the text on a page, in pixels of the layout.
    h: i32,
    fonts: HashMap<Source, Option<Embedded>>,
    /// Those that are on a page already, by their numbers in the document.
    pictures: HashMap<usize, Option<Image>>,
}

impl<'a> Pen<'a> {
    pub fn new(theme: &'a Theme, seen: &'a Seen, h: i32) -> Self {
        Pen { theme, seen, h, fonts: HashMap::new(), pictures: HashMap::new() }
    }

    /// Returns the links in the row. `w` is the width of the text, in pixels of the layout.
    pub fn row(&mut self, surface: &mut Surface, row: &DocumentRow, w: f32) -> Vec<Annotation> {
        let Some(letters) = &row.letters else { return Vec::new() };
        self.beside(surface, row, w);
        self.number_of(surface, row);
        for (at, place) in row.pictures() {
            self.picture(surface, at, place);
        }
        let line = self.seen.lines.get(row.line).map_or("", |line| &line.text);
        let mut links = Vec::new();
        let start = letters.x_at(row.range.start);
        for run in &letters.runs {
            let range = run.range.start.max(row.range.start)..run.range.end.min(row.range.end);
            if range.start >= range.end || run.picture.is_some() {
                continue;
            }
            let text = &letters.text[range.clone()];
            let left = row.rect.x as f32 - start;
            let (from, to) = (left + letters.x_at(range.start), left + letters.x_at(range.end));
            let words = row.words();
            let (top, h) = (words.y as f32, words.h as f32);
            let base = top + (h + run.font.face.cap_height() * run.font.size) / 2.0;
            let ink = ink_of(self.theme, &run.looks);
            self.letters(surface, (from, base), text, run.font, ink);
            let has = |look| run.looks.contains(&look);
            let thick = run.font.size / 14.0;
            if has(MarkLook::Underlined) || has(MarkLook::Link) {
                fill(surface, (from, base + run.font.size * 0.14, to - from, thick), ink);
            }
            if has(MarkLook::Struck) {
                fill(surface, (from, base - run.font.size * 0.26, to - from, thick), ink);
            }
            let whole = &letters.text[run.range.clone()];
            let end = letters.letter_at(run.range.end.saturating_sub(1)) + 1;
            if let Some(address) = address(whole, &run.looks, line, end)
                && let Some(place) = place((from, top, to - from, h))
            {
                let target = Target::Action(Action::Link(LinkAction::new(address)));
                links.push(Annotation::new_link(LinkAnnotation::new(place, target), None));
            }
        }
        links
    }

    fn picture(&mut self, surface: &mut Surface, at: usize, place: DrawnAt) {
        let Some(picture) = self.seen.pictures.get(at) else { return };
        let image = self.pictures.entry(at).or_insert_with(|| image_of(picture));
        let (w, h) = (place.w as f32 * POINTS, place.h as f32 * POINTS);
        if let Some((image, size)) = image.clone().zip(Size::from_wh(w, h)) {
            let Point { x, y } = point(place.x as f32, place.y as f32);
            surface.push_transform(&Transform::from_translate(x, y));
            surface.draw_image(image, size);
            surface.pop();
        }
    }

    /// The number of a page, in the middle of the paper.
    pub fn number(&mut self, surface: &mut Surface, number: &str, width: f32, y: f32) {
        let font = self.theme.small;
        let x = (width / POINTS - text::measure(number, font)) / 2.0;
        let place = (x - MARGIN / POINTS, (y - MARGIN) / POINTS);
        self.letters(surface, place, number, font, self.theme.dim);
    }

    /// The number of a line in a list, and the edges of a cell, of which only a part can be on this page.
    fn number_of(&mut self, surface: &mut Surface, row: &DocumentRow) {
        let number = self.seen.number(row.line);
        if row.range.start == 0 && !number.is_empty() {
            let x = row.rect.x - after_number(row.font) - text_width(row.font, number);
            let base = row.font.face.cap_height() * row.font.size;
            let words = row.words();
            let y = words.y as f32 + (words.h as f32 + base) / 2.0;
            self.letters(surface, (x as f32, y), number, row.font, self.theme.text);
        }
        for edge in row.cell.into_iter().flat_map(edges) {
            let (top, bottom) = (edge.y.max(0), edge.bottom().min(self.h));
            if top < bottom {
                let area = (edge.x as f32, top as f32, edge.w as f32, (bottom - top) as f32);
                fill(surface, area, self.theme.line);
            }
        }
    }

    fn beside(&self, surface: &mut Surface, row: &DocumentRow, w: f32) {
        let theme = self.theme;
        let (x, y, h) = (row.rect.x as f32, row.rect.y as f32, row.rect.h as f32);
        let left = x - beside(row) as f32;
        match self.seen.kind(row.line) {
            LineKind::Bullet if row.range.start == 0 => {
                let words = row.words();
                let (y, h) = (words.y as f32, words.h as f32);
                let spaces = row.letters.as_ref().map_or(0.0, |letters| {
                    letters.x_at(letters.text.len() - letters.text.trim_start_matches(' ').len())
                });
                let size = row.font.size * 0.32;
                circle(surface, (left + spaces + size / 2.0, y + h / 2.0), size / 2.0, theme.text);
            }
            LineKind::Quote => fill(surface, (left, y, 2.5, h), theme.line),
            LineKind::Code => fill(surface, (left, y, w - left, h), Rgba(0xf4, 0xf4, 0xf5, 255)),
            _ => {}
        }
    }

    /// One line of letters that begins at `x` and stands on `y`.
    fn letters(
        &mut self,
        surface: &mut Surface,
        (x, y): (f32, f32),
        text: &str,
        font: Font,
        ink: Rgba,
    ) {
        let run = shape(text, font);
        surface.set_fill(Some(paint(ink)));
        let Point { x, y } = point(x, y);
        // From here on `x` and `y` are from the start of the letters.
        surface.push_transform(&match font.leans {
            true => Transform::from_row(1.0, 0.0, -LEAN, 1.0, x, y),
            false => Transform::from_translate(x, y),
        });
        let size = font.size * POINTS;
        let mut ends: Vec<usize> = run.glyphs.iter().map(|glyph| glyph.byte).collect();
        ends.push(text.len());
        ends.sort_unstable();
        // The letters that a glyph stands for end where those of another one begin.
        let letters_of = |byte: usize| -> Range<usize> {
            byte..ends[ends.partition_point(|end| *end <= byte).min(ends.len() - 1)]
        };
        for part in run.glyphs.chunk_by(|a, b| a.source == b.source) {
            let source = part[0].source;
            let embedded = self.fonts.entry(source).or_insert_with(|| {
                text::bytes_of(source).and_then(|bytes| Embedded::new(bytes.into(), 0))
            });
            let Some(embedded) = embedded.clone() else { continue };
            let start = part[0].x;
            let mut glyphs = Vec::with_capacity(part.len());
            for (at, glyph) in part.iter().enumerate() {
                let next = part.get(at + 1).map_or(run.width, |next| next.x);
                glyphs.push(KrillaGlyph::new(
                    GlyphId::new(glyph.id),
                    (next - glyph.x) / font.size,
                    0.0,
                    glyph.up / font.size,
                    0.0,
                    letters_of(glyph.byte),
                    None,
                ));
            }
            let start = Point::from_xy(start * POINTS, 0.0);
            surface.draw_glyphs(start, &glyphs, embedded, text, size, false);
        }
        surface.pop();
    }
}

/// From a place in the layout to one on the paper.
fn point(x: f32, y: f32) -> Point {
    Point::from_xy(MARGIN + x * POINTS, MARGIN + y * POINTS)
}

fn place((x, y, w, h): (f32, f32, f32, f32)) -> Option<Rect> {
    let Point { x, y } = point(x, y);
    Rect::from_xywh(x, y, w * POINTS, h * POINTS)
}

fn paint(ink: Rgba) -> Fill {
    Fill { paint: rgb::Color::new(ink.0, ink.1, ink.2).into(), ..Fill::default() }
}

fn fill(surface: &mut Surface, area: (f32, f32, f32, f32), ink: Rgba) {
    let mut path = PathBuilder::new();
    place(area).into_iter().for_each(|area| path.push_rect(area));
    draw(surface, path, ink);
}

fn circle(surface: &mut Surface, (x, y): (f32, f32), radius: f32, ink: Rgba) {
    /// How far the handles of a quarter are from its ends.
    const HANDLE: f32 = 0.552_28;
    let Point { x, y } = point(x, y);
    let r = radius * POINTS;
    let k = r * HANDLE;
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.cubic_to(x + r, y + k, x + k, y + r, x, y + r);
    path.cubic_to(x - k, y + r, x - r, y + k, x - r, y);
    path.cubic_to(x - r, y - k, x - k, y - r, x, y - r);
    path.cubic_to(x + k, y - r, x + r, y - k, x + r, y);
    path.close();
    draw(surface, path, ink);
}

fn draw(surface: &mut Surface, path: PathBuilder, ink: Rgba) {
    let Some(path) = path.finish() else { return };
    surface.set_fill(Some(paint(ink)));
    surface.draw_path(&path);
}

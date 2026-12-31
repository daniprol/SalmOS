//! The letters on a page of a PDF. A PDF has no lines and no words, only letters at places, so this lets hayro draw the page
//! and writes down where each letter would be.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::hayro_syntax::object::Dict;
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::kurbo::{BezPath, Point, Rect};

use super::layout::{Letter, lines_of};

/// In thousandths of the size of the letters, when a font doesn't say how wide one is.
const USUAL_WIDTH: f64 = 500.0;

/// The words of a page as lines. Empty when it has none, or when its fonts don't say which letters they show.
pub fn words_of<'a>(sheet: &'a Page<'a>, cache: &InterpreterCache<'a>) -> String {
    let (width, height) = sheet.render_dimensions();
    let area = Rect::new(0.0, 0.0, width.into(), height.into());
    let upright = sheet.initial_transform(true).to_kurbo();
    let settings = InterpreterSettings::default();
    let mut context = Context::new(upright, area, cache, sheet.xref(), settings);
    let mut letters = Letters { area, found: Vec::new(), unknown: 0 };
    interpret_page(sheet, &mut context, &mut letters);
    // Whoever reads only some of the letters doesn't know what is missing. The page as a picture has all of them.
    if letters.unknown * 5 > letters.found.len() {
        return String::new();
    }
    lines_of(letters.found)
}

struct Letters {
    area: Rect,
    found: Vec<Letter>,
    /// How many have no meaning that the file tells.
    unknown: usize,
}

impl<'a> Device<'a> for Letters {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(letter)) => letter.to_string(),
                Some(BfString::String(letters)) => letters,
                None => String::new(),
            };
            let is_known = |it: char| !matches!(it, '\0' | '\u{fffd}' | '\u{e000}'..='\u{f8ff}');
            let text: String = text.chars().filter(|it| is_known(*it)).collect();
            let width = match &**glyph {
                Glyph::Outline(it) => it.advance_width(),
                Glyph::Type3(it) => it.advance_width(),
            };
            let width = width.map_or(USUAL_WIDTH, f64::from);
            let place = props.transform * glyph.transform();
            let start = place * Point::ZERO;
            if !self.area.contains(start) {
                continue;
            }
            if text.is_empty() {
                self.unknown += 1;
                continue;
            }
            let size = (place * Point::new(0.0, 1000.0) - start).hypot();
            self.found.push(Letter { text, start, end: place * Point::new(width, 0.0), size });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
    fn begin_marked_content(&mut self, _: &[u8], _: Option<&Dict<'_>>) {}
}

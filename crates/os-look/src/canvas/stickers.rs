//! Glyphs in colour, such as emoji. Fonts have them as pictures that are much bigger than text, or as many
//! layers, so each one is drawn once and made small with care.

use std::collections::HashMap;
use std::sync::Arc;

use vello_cpu::color::PremulRgba8;
use vello_cpu::peniko::FontData;
use vello_cpu::{Glyph, Pixmap, RenderContext, Resources};

use super::{Canvas, paint, rect};
use crate::skin::Rgba;
use crate::text::Source;

/// So many stickers are remembered. More are on the screen only if somebody wants to be a nuisance.
const MOST: usize = 2000;
/// They are drawn about this big first. The pictures in fonts have this size too.
const BIG: f32 = 112.0;
/// The box of a sticker, as parts of the size of the letters: how far it goes to the left of the glyph and
/// above its baseline, and how big it is.
const LEFT: f32 = 0.25;
const ABOVE: f32 = 1.25;
const WIDTH: f32 = 2.0;
const HEIGHT: f32 = 1.75;

/// By font, glyph, size and ink.
pub(super) type Stickers = HashMap<(Source, u32, u32, Rgba), Arc<Pixmap>>;

impl Canvas {
    /// Draws a glyph with its colours. `size` and `at`, where its baseline starts, are in screen pixels.
    pub(super) fn sticker(
        &mut self,
        source: Source,
        font: &FontData,
        id: u32,
        size: f32,
        ink: Rgba,
        at: (f32, f32),
    ) {
        if self.stickers.len() >= MOST {
            self.stickers.clear();
        }
        let draw = || Arc::new(draw(font, id, size, ink));
        let key = (source, id, size.to_bits(), ink);
        let sticker = self.stickers.entry(key).or_insert_with(draw).clone();
        let (x, y) = (at.0.round() - (size * LEFT).ceil(), at.1.round() - (size * ABOVE).ceil());
        let k = self.scale;
        let (w, h) = (sticker.width() as f32, sticker.height() as f32);
        self.stamp(rect(x / k, y / k, w / k, h / k), &sticker, false);
    }
}

/// Draws a glyph big, and makes it small: each pixel is the middle of a square of big ones.
fn draw(font: &FontData, id: u32, size: f32, ink: Rgba) -> Pixmap {
    let times = (BIG / size).ceil().clamp(1.0, 16.0) as u16;
    let (w, h) = ((size * WIDTH).ceil() as u16, (size * HEIGHT).ceil() as u16);
    let big = f32::from(times);
    let glyph = Glyph { id, x: (size * LEFT).ceil() * big, y: (size * ABOVE).ceil() * big };
    let mut context = RenderContext::new(w * times, h * times);
    let (mut drawn, mut small) = (Pixmap::new(w * times, h * times), Pixmap::new(w, h));
    let mut resources = Resources::new();
    context.set_paint(paint(ink));
    let glyphs = context.glyph_run(&mut resources, font).font_size(size * big).hint(false);
    let _ = glyphs.fill_glyphs([glyph].into_iter());
    context.flush();
    context.render(&mut drawn, &mut resources);
    let count = u32::from(times) * u32::from(times);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0; 4];
            for from in 0..count as u16 {
                let pixel = drawn.sample(x * times + from % times, y * times + from / times);
                let parts = [pixel.r, pixel.g, pixel.b, pixel.a];
                sum = std::array::from_fn(|part| sum[part] + u32::from(parts[part]));
            }
            let [r, g, b, a] = sum.map(|sum| ((sum + count / 2) / count) as u8);
            small.set_pixel(x, y, PremulRgba8 { r, g, b, a });
        }
    }
    small
}

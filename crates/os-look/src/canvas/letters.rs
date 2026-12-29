//! Text on the paper.

use std::hash::Hash;

use vello_cpu::kurbo::{Affine, Rect as KRect};

use super::changed::hash_all;
use super::{Canvas, Rect, paint};
use crate::skin::Rgba;
use crate::text::{self, Font, Glyph, Source};

/// How far letters lean: about 11 degrees.
const LEAN: f64 = 0.2;

impl Canvas {
    pub fn measure(&mut self, s: &str, f: Font) -> f32 {
        text::measure(s, f)
    }

    /// Draws one line of text with its baseline at `y`. Returns where it ends.
    pub fn text(&mut self, x: f32, y: f32, s: &str, f: Font, c: Rgba) -> f32 {
        if s.is_empty() || c.3 == 0 {
            return x;
        }
        let k = self.scale;
        let run = text::shape(s, f);
        let (px, py) = if f.face.is_pixel() {
            ((x * k).round(), (y * k).round())
        } else {
            (x * k, (y * k).round())
        };
        // Letters can go beyond their line, above all accents and emoji.
        let size = f.size * k;
        let (left, right) = (px - size, px + run.width * k + size);
        let place =
            KRect::new(left as f64, (py - size * 1.8) as f64, right as f64, (py + size) as f64);
        let look = |it: &mut _| {
            (s, f.face, f.leans, c).hash(it);
            hash_all(&[px, py, f.size, f.track], it);
        };
        if !self.changed.wants("text", place, look) {
            return x + run.width;
        }
        self.ctx.set_paint(paint(c));
        self.ctx.set_transform(Affine::IDENTITY);
        for part in run.glyphs.chunk_by(|a, b| a.source == b.source) {
            let source = part[0].source;
            let Some(font) = text::loaded(source) else { continue };
            if f.face.is_pixel() {
                // The strokes of Chinese and Arabic letters are too thin to have hard edges.
                let is_sharp = matches!(source, Source::BuiltIn(_));
                self.ctx.set_aliasing_threshold(is_sharp.then_some(110));
            }
            let place = |g: &Glyph| (px + g.x * k, py - g.up * k);
            if font.has_colours {
                for glyph in part {
                    self.sticker(source, &font.data, glyph.id, f.size * k, c, place(glyph));
                }
                self.ctx.set_paint(paint(c));
                continue;
            }
            let glyphs = part.iter().map(|g| {
                let (x, y) = place(g);
                vello_cpu::Glyph { id: g.id, x, y }
            });
            let run = self.ctx.glyph_run(&mut self.res, &font.data).font_size(f.size * k);
            let _ = if f.leans {
                run.glyph_transform(Affine::skew(-LEAN, 0.)).hint(false).fill_glyphs(glyphs)
            } else {
                run.hint(!is_pixel(source)).fill_glyphs(glyphs)
            };
        }
        self.ctx.set_aliasing_threshold(None);
        x + run.width
    }

    /// Text in the middle of a height: capitals are centred, as the eye expects.
    pub fn label(&mut self, r: Rect, s: &str, f: Font, c: Rgba, align: f32) -> f32 {
        let w = self.measure(s, f);
        let cap = f.face.cap_height() * f.size;
        let y = ((r.y + (r.h + cap) / 2.) * self.scale).round() / self.scale;
        let mut x = r.x + (r.w - w) * align;
        if align > 0. {
            x = (x * self.scale).round() / self.scale
        }
        self.text(x, y, s, f, c)
    }
    /// Cuts the text with an ellipsis when it is wider than `r`.
    pub fn label_cut(&mut self, r: Rect, s: &str, f: Font, c: Rgba, align: f32) {
        let fits = self.measure(s, f) <= r.w + 0.5;
        if fits {
            self.label(r, s, f, c, align);
        } else {
            self.label(r, &text::shorten(s, f, r.w), f, c, 0.);
        }
    }
}

fn is_pixel(source: Source) -> bool {
    matches!(source, Source::BuiltIn(face) if face.is_pixel())
}

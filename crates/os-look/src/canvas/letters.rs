//! Text on the paper.

use vello_cpu::kurbo::Affine;

use super::{Canvas, Rect, paint};
use crate::skin::Rgba;
use crate::text::{self, Font};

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
        if f.face.is_pixel() {
            self.ctx.set_aliasing_threshold(Some(110))
        }
        self.ctx.set_paint(paint(c));
        self.ctx.set_transform(Affine::IDENTITY);
        for part in run.glyphs.chunk_by(|a, b| a.face == b.face) {
            let face = part[0].face;
            let data = text::data(face);
            let glyphs = part.iter().map(|g| vello_cpu::Glyph { id: g.id, x: px + g.x * k, y: py });
            let _ = self
                .ctx
                .glyph_run(&mut self.res, &data)
                .font_size(f.size * k)
                .hint(!face.is_pixel())
                .fill_glyphs(glyphs);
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

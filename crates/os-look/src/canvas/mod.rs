//! Paper to draw on: shapes, letters and pictures in logical pixels, on top of `vello_cpu`.

use std::hash::Hash;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{BezPath, Rect as KRect, RoundedRect, RoundedRectRadii, Shape};
use vello_cpu::peniko::{ColorStop, ColorStops};
use vello_cpu::{Pixmap, RasterizerSettings, RenderContext, RenderSettings, Resources, TargetInit};

use crate::skin::Rgba;
use changed::{Changed, Mode, hash_all};

mod boxes;
mod changed;
mod letters;
mod pictures;
mod rect;
mod shadows;
mod shapes;
mod stickers;

#[cfg(test)]
mod tests;

pub use rect::{Rect, rect};

pub type Radii = [f32; 4]; // top left, top right, bottom right, bottom left

pub struct Canvas {
    ctx: RenderContext,
    /// The same without threads, for small parts of a large sheet.
    small: RenderContext,
    res: Resources,
    stickers: stickers::Stickers,
    shadows: shadows::Shadows,
    changed: Changed,
    pub pix: Pixmap,
    pub scale: f32,
    pub w: f32,
    pub h: f32,
}

fn paint(c: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.0, c.1, c.2, c.3)
}

fn stops(list: &[(f32, Rgba)]) -> ColorStops {
    ColorStops(list.iter().map(|(at, c)| ColorStop::from((*at, paint(*c)))).collect())
}

/// With fewer pixels, starting threads takes longer than what they save. Only for the feature `threads`.
const LARGE: f64 = 1_000_000.;

impl Canvas {
    pub fn new(w: f32, h: f32, scale: f32) -> Self {
        let (pw, ph) = ((w * scale).round() as u16, (h * scale).round() as u16);
        let alone = RenderSettings { num_threads: 0, ..Default::default() };
        let is_large = f64::from(pw) * f64::from(ph) >= LARGE;
        let settings = if is_large { RenderSettings::default() } else { alone };
        Canvas {
            ctx: RenderContext::new_with(pw, ph, settings),
            small: RenderContext::new_with(pw, ph, alone),
            res: Resources::new(),
            stickers: Default::default(),
            shadows: Default::default(),
            changed: Default::default(),
            pix: Pixmap::new(pw, ph),
            scale,
            w,
            h,
        }
    }

    /// Starts a picture from scratch.
    pub fn begin(&mut self) {
        self.ctx.reset();
    }

    /// Everything drawn since `begin` becomes pixels.
    pub fn finish(&mut self) {
        self.ctx.flush();
        self.ctx.render(&mut self.pix, &mut self.res);
    }

    /// Makes the last picture into a new one. `draw` has to draw the whole sheet, and to do the same each time:
    /// first everything is only noted, then drawn where it differs from the last picture.
    pub fn draw_changes(&mut self, mut draw: impl FnMut(&mut Canvas)) {
        self.changed.start();
        draw(self);
        let sheet = self.sheet();
        self.changed.compare(sheet);
        self.changed.mode = Mode::DrawsParts;
        if !self.changed.parts.is_empty() {
            self.draw_parts(draw);
        }
        self.changed.mode = Mode::Draws;
    }

    fn draw_parts(&mut self, mut draw: impl FnMut(&mut Canvas)) {
        let is_small = self.changed.parts.iter().map(|part| part.area()).sum::<f64>() < LARGE;
        if is_small {
            std::mem::swap(&mut self.ctx, &mut self.small);
        }
        let mut parts = BezPath::new();
        self.changed.parts.iter().for_each(|part| parts.extend(part.path_elements(0.1)));
        self.ctx.reset();
        self.ctx.push_clip_path(&parts);
        draw(self);
        self.ctx.pop_clip();
        self.ctx.flush();
        let settings =
            RasterizerSettings { target_init: TargetInit::SrcOver, ..Default::default() };
        self.ctx.render_with(&mut self.pix, &mut self.res, settings);
        if is_small {
            std::mem::swap(&mut self.ctx, &mut self.small);
        }
    }

    /// Where the last [`Canvas::draw_changes`] changed the sheet: left, top, right and bottom in screen pixels.
    pub fn changed_parts(&self) -> impl Iterator<Item = [usize; 4]> {
        self.changed.parts.iter().map(|it| [it.x0, it.y0, it.x1, it.y1].map(|at| at as usize))
    }

    fn sheet(&self) -> KRect {
        KRect::new(0., 0., self.pix.width().into(), self.pix.height().into())
    }

    /// Screen pixels: edges always fall between two of them, so lines stay sharp at any scale.
    fn snap(&self, r: Rect) -> KRect {
        let s = self.scale;
        KRect::new(
            (r.x * s).round() as f64,
            (r.y * s).round() as f64,
            (r.right() * s).round() as f64,
            (r.bottom() * s).round() as f64,
        )
    }
    fn rounded(&self, r: Rect, radii: Radii) -> RoundedRect {
        let k = self.snap(r);
        let most = k.width().min(k.height()) / 2.;
        let [a, b, c, d] = radii.map(|v| ((v * self.scale) as f64).clamp(0., most));
        k.to_rounded_rect(RoundedRectRadii::new(a, b, c, d))
    }
    /// The width of a line on the screen: at least one whole pixel.
    pub fn hair(&self, width: f32) -> f32 {
        (width * self.scale).round().max(1.) / self.scale
    }

    pub fn rect(&mut self, r: Rect, c: Rgba) {
        if c.3 == 0 || r.w <= 0. || r.h <= 0. {
            return;
        }
        let k = self.snap(r);
        if self.changed.wants("rect", k, |it| c.hash(it)) {
            self.ctx.set_paint(paint(c));
            self.ctx.fill_rect(&k);
        }
    }

    pub fn clip(&mut self, r: Rect, radii: Radii) {
        let k = self.snap(r);
        if !self.changed.opens("clip", Some(k), |it| hash_all(&radii, it)) {
            return;
        }
        let p = if radii == [0.; 4] { k.to_path(0.1) } else { self.rounded(r, radii).to_path(0.1) };
        self.ctx.push_clip_path(&p);
    }
    pub fn unclip(&mut self) {
        if self.changed.closes() {
            self.ctx.pop_clip();
        }
    }
    pub fn fade(&mut self, opacity: f32) {
        if self.changed.opens("fade", None, |it| hash_all(&[opacity], it)) {
            self.ctx.push_opacity_layer(opacity);
        }
    }
    pub fn unfade(&mut self) {
        if self.changed.closes() {
            self.ctx.pop_layer();
        }
    }

    /// Whether shapes get edges without smoothing.
    pub fn sharp(&mut self, on: bool) {
        self.changed.is_sharp = on;
        self.ctx.set_aliasing_threshold(if on { Some(128) } else { None });
    }
}

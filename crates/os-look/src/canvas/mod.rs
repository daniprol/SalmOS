//! Paper to draw on: shapes, letters and pictures in logical pixels, on top of `vello_cpu`.

use std::sync::Arc;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{
    Affine, BezPath, Cap, Join, Point, Rect as KRect, RoundedRect, RoundedRectRadii, Shape, Stroke,
};
use vello_cpu::peniko::{
    ColorStop, ColorStops, Extend, Gradient, ImageAlphaType, ImageQuality, ImageSampler,
    RadialGradientPosition,
};
use vello_cpu::{
    Image, ImageSource, PixelMetadata, Pixmap, RenderContext, RenderSettings, Resources,
};

use crate::skin::{Fill, Rgba};
use changed::{bits, hash_fill, hash_path};
use std::hash::Hash;

mod boxes;
mod changed;
mod letters;
mod rect;
mod stickers;

pub use rect::{Rect, rect};

/// Trial: which ideas are on.
pub fn tries(what: &str) -> bool {
    static TRY: std::sync::LazyLock<String> =
        std::sync::LazyLock::new(|| std::env::var("TRY").unwrap_or_default());
    TRY.contains(what)
}

pub type Radii = [f32; 4]; // top left, top right, bottom right, bottom left

pub struct Canvas {
    ctx: RenderContext,
    res: Resources,
    stickers: stickers::Stickers,
    changed: changed::Changed,
    /// Without threads, for small parts.
    small: RenderContext,
    shadows: Vec<(boxes::ShadowKey, Arc<Pixmap>)>,
    pub pix: Pixmap,
    /// Trial: what `flush` and `render` took, in ms.
    pub spent: [f64; 2],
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
const LARGE: usize = 1_000_000;

impl Canvas {
    pub fn new(w: f32, h: f32, scale: f32) -> Self {
        let (pw, ph) = ((w * scale).round() as u16, (h * scale).round() as u16);
        let mut settings = RenderSettings::default();
        if usize::from(pw) * usize::from(ph) < LARGE {
            settings.num_threads = 0;
        }
        if let Some(n) = std::env::var("T").ok().and_then(|n| n.parse().ok()) {
            settings.num_threads = n;
        }
        let small = RenderSettings { num_threads: 0, ..settings };
        Canvas {
            changed: Default::default(),
            small: RenderContext::new_with(pw, ph, small),
            shadows: Vec::new(),
            ctx: RenderContext::new_with(pw, ph, settings),
            res: Resources::new(),
            stickers: Default::default(),
            pix: Pixmap::new(pw, ph),
            spent: [0.0; 2],
            scale,
            w,
            h,
        }
    }

    pub fn begin(&mut self) {
        self.ctx.reset();
    }

    /// Everything drawn since `begin` becomes pixels.
    pub fn finish(&mut self) {
        let start = std::time::Instant::now();
        self.ctx.flush();
        let flushed = start.elapsed().as_secs_f64() * 1e3;
        self.ctx.render(&mut self.pix, &mut self.res);
        self.spent = [flushed, start.elapsed().as_secs_f64() * 1e3 - flushed];
    }

    /// From now on, everything is only noted. [`Canvas::draw_changed`] ends that.
    pub fn note(&mut self) {
        self.changed.start();
    }

    /// After [`Canvas::note`], for the first picture: everything is new.
    pub fn draw_all(&mut self) {
        self.changed.compare(KRect::new(0., 0., self.pix.width().into(), self.pix.height().into()));
        self.changed.mode = changed::Mode::Draws;
    }

    /// Whoever noted everything draws it again now, and then calls [`Canvas::finish_changed`]. Returns whether
    /// anything differs from the last picture.
    pub fn draw_changed(&mut self) -> bool {
        self.changed.compare(KRect::new(0., 0., self.pix.width().into(), self.pix.height().into()));
        let parts = &self.changed.parts;
        if parts.is_empty() {
            self.changed.mode = changed::Mode::Draws;
            return false;
        }
        self.changed.mode = changed::Mode::DrawsParts;
        if self.is_small() {
            std::mem::swap(&mut self.ctx, &mut self.small);
        }
        self.ctx.reset();
        let mut clip = BezPath::new();
        self.changed.parts.iter().for_each(|part| clip.extend(part.path_elements(0.1)));
        self.ctx.push_clip_path(&clip);
        true
    }

    fn is_small(&self) -> bool {
        self.changed.parts.iter().map(|part| part.area()).sum::<f64>() < 400_000.
    }

    pub fn finish_changed(&mut self) {
        self.ctx.pop_clip();
        let start = std::time::Instant::now();
        self.ctx.flush();
        let settings = vello_cpu::RasterizerSettings {
            target_init: vello_cpu::TargetInit::SrcOver,
            ..Default::default()
        };
        self.ctx.render_with(&mut self.pix, &mut self.res, settings);
        if self.is_small() {
            std::mem::swap(&mut self.ctx, &mut self.small);
        }
        self.changed.mode = changed::Mode::Draws;
        self.spent = [start.elapsed().as_secs_f64() * 1e3, 0.];
    }

    /// The parts of the sheet that the last drawing changed, as left, top, right and bottom.
    pub fn changed_parts(&self) -> Vec<[usize; 4]> {
        self.changed
            .parts
            .iter()
            .map(|it| [it.x0, it.y0, it.x1, it.y1].map(|at| at as usize))
            .collect()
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
        if !self.changed.wants(k, |it| (1, c).hash(it)) {
            return;
        }
        self.ctx.set_paint(paint(c));
        self.ctx.fill_rect(&k);
    }

    pub fn clip(&mut self, r: Rect, radii: Radii) {
        let k = self.snap(r);
        let place = |it: &mut _| {
            [k.x0, k.y0, k.x1, k.y1].map(f64::to_bits).hash(it);
            bits(&radii, it);
        };
        if !self.changed.opens(Some(k), place) {
            return;
        }
        let p = if radii == [0.; 4] {
            self.snap(r).to_path(0.1)
        } else {
            self.rounded(r, radii).to_path(0.1)
        };
        self.ctx.push_clip_path(&p);
    }
    pub fn unclip(&mut self) {
        if self.changed.closes() {
            self.ctx.pop_clip();
        }
    }
    pub fn fade(&mut self, opacity: f32) {
        if self.changed.opens(None, |it| bits(&[2., opacity], it)) {
            self.ctx.push_opacity_layer(opacity);
        }
    }
    pub fn unfade(&mut self) {
        if self.changed.closes() {
            self.ctx.pop_layer();
        }
    }

    /// A path in its own units, moved to `x`, `y` and enlarged by `k`.
    pub fn path(&mut self, p: &BezPath, x: f32, y: f32, k: f32, fill: &Fill) {
        let s = self.scale as f64;
        let t = Affine::translate(((x as f64) * s, (y as f64) * s)) * Affine::scale(k as f64 * s);
        let q = t * p.clone();
        let b = q.bounding_box();
        if !self
            .changed
            .wants(b.inflate(1., 1.), |it| (hash_path(&q, it), hash_fill(fill, it)).hash(it))
        {
            return;
        }
        if self.set_fill(fill, b) {
            self.ctx.fill_path(&q)
        }
    }
    pub fn stroke(&mut self, p: &BezPath, x: f32, y: f32, k: f32, width: f32, c: Rgba) {
        let s = self.scale as f64;
        let t = Affine::translate(((x as f64) * s, (y as f64) * s)) * Affine::scale(k as f64 * s);
        let q = t * p.clone();
        let place = q.bounding_box().inflate(width as f64 * s + 1., width as f64 * s + 1.);
        if !self.changed.wants(place, |it| (hash_path(&q, it), width.to_bits(), c).hash(it)) {
            return;
        }
        self.ctx.set_paint(paint(c));
        self.ctx
            .set_stroke(Stroke::new(width as f64 * s).with_caps(Cap::Round).with_join(Join::Round));
        self.ctx.stroke_path(&q);
    }
    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, inner: Rgba, outer: Rgba) {
        let s = self.scale;
        let c = Point::new((cx * s) as f64, (cy * s) as f64);
        let all = KRect::new(0., 0., (self.w * s) as f64, (self.h * s) as f64);
        let what = |it: &mut _| (bits(&[3., cx, cy, radius], it), inner, outer).hash(it);
        if !self.changed.wants(all, what) {
            return;
        }
        self.ctx.set_paint(Gradient {
            kind: RadialGradientPosition {
                start_center: c,
                start_radius: 0.,
                end_center: c,
                end_radius: radius * s,
            }
            .into(),
            stops: stops(&[(0., inner), (1., outer)]),
            extend: Extend::Pad,
            ..Default::default()
        });
        self.ctx.fill_rect(&KRect::new(0., 0., (self.w * s) as f64, (self.h * s) as f64));
    }

    /// Pixels at a whole number of screen pixels each.
    pub fn picture(&mut self, r: Rect, w: u16, h: u16, rgba: &[u8], smooth: bool) {
        if !self.changed.wants(self.snap(r), |it| (rgba, w, h, smooth).hash(it)) {
            return;
        }
        let metadata = PixelMetadata::new(ImageAlphaType::Alpha, true);
        let picture = Pixmap::from_parts(rgba.to_vec(), w, h, metadata);
        self.stamp(r, &Arc::new(picture), smooth);
    }

    /// Something that was drawn before.
    pub fn stamp(&mut self, r: Rect, picture: &Arc<Pixmap>, smooth: bool) {
        let (w, h) = (picture.width(), picture.height());
        let k = self.snap(r);
        if !self.changed.wants(k, |it| (Arc::as_ptr(picture), smooth).hash(it)) {
            return;
        }
        self.ctx.set_paint(Image {
            image: ImageSource::Pixmap(picture.clone()),
            sampler: ImageSampler {
                quality: if smooth { ImageQuality::Medium } else { ImageQuality::Low },
                ..Default::default()
            },
        });
        self.ctx.set_paint_transform(
            Affine::translate((k.x0, k.y0))
                * Affine::scale_non_uniform(k.width() / w as f64, k.height() / h as f64),
        );
        self.ctx.fill_rect(&k);
        self.ctx.reset_paint_transform();
    }

    pub fn sharp(&mut self, on: bool) {
        if on {
            self.changed.opens(None, |it| 5.hash(it))
        } else {
            self.changed.closes()
        };
        self.ctx.set_aliasing_threshold(if on { Some(128) } else { None });
    }
}

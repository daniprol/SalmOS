//! Paper to draw on: shapes, letters and pictures in logical pixels, on top of `vello_cpu`.

use std::sync::Arc;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{
    Affine, BezPath, Cap, Join, Point, Rect as KRect, RoundedRect, RoundedRectRadii, Shape, Stroke,
};
use vello_cpu::peniko::{
    ColorStop, ColorStops, Extend, Fill as Rule, Gradient, ImageAlphaType, ImageQuality,
    ImageSampler, LinearGradientPosition, RadialGradientPosition,
};
use vello_cpu::{Image, ImageSource, PixelMetadata, Pixmap, RenderContext, Resources};

use crate::skin::{Fill, Rgba, Shadow, Skin};
use crate::text::{self, Font};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, by: f32) -> Rect {
        rect(self.x + by, self.y + by, (self.w - by * 2.).max(0.), (self.h - by * 2.).max(0.))
    }
    pub fn grow(&self, by: f32) -> Rect {
        rect(self.x - by, self.y - by, self.w + by * 2., self.h + by * 2.)
    }
    pub fn shift(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// A box of this size in the middle.
    pub fn middle(&self, w: f32, h: f32) -> Rect {
        rect((self.x + (self.w - w) / 2.).round(), (self.y + (self.h - h) / 2.).round(), w, h)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

pub type Radii = [f32; 4]; // top left, top right, bottom right, bottom left

pub struct Canvas {
    ctx: RenderContext,
    res: Resources,
    pub pix: Pixmap,
    pub scale: f32,
    pub w: f32,
    pub h: f32,
    /// Letters without grey edges, for themes from the time before antialiasing.
    pub jagged: bool,
}

fn paint(c: Rgba) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(c.0, c.1, c.2, c.3)
}

fn stops(list: &[(f32, Rgba)]) -> ColorStops {
    ColorStops(list.iter().map(|(at, c)| ColorStop::from((*at, paint(*c)))).collect())
}

impl Canvas {
    pub fn new(w: f32, h: f32, scale: f32) -> Self {
        let (pw, ph) = ((w * scale).round() as u16, (h * scale).round() as u16);
        Canvas {
            ctx: RenderContext::new(pw, ph),
            res: Resources::new(),
            pix: Pixmap::new(pw, ph),
            scale,
            w,
            h,
            jagged: false,
        }
    }

    pub fn begin(&mut self) {
        self.ctx.reset();
        self.jagged = false;
    }

    /// Everything drawn since `begin` becomes pixels.
    pub fn finish(&mut self) {
        self.ctx.flush();
        self.ctx.render(&mut self.pix, &mut self.res);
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
        self.ctx.set_paint(paint(c));
        self.ctx.fill_rect(&k);
    }

    fn set_fill(&mut self, fill: &Fill, k: KRect) -> bool {
        match fill {
            Fill::None => return false,
            Fill::Solid(c) => self.ctx.set_paint(paint(*c)),
            Fill::Down(list) => self.ctx.set_paint(Gradient {
                kind: LinearGradientPosition {
                    start: Point::new(k.x0, k.y0),
                    end: Point::new(k.x0, k.y1),
                }
                .into(),
                stops: stops(list),
                extend: Extend::Pad,
                ..Default::default()
            }),
            Fill::Across(list) => self.ctx.set_paint(Gradient {
                kind: LinearGradientPosition {
                    start: Point::new(k.x0, k.y0),
                    end: Point::new(k.x1, k.y0),
                }
                .into(),
                stops: stops(list),
                extend: Extend::Pad,
                ..Default::default()
            }),
            Fill::Diagonal(list) => self.ctx.set_paint(Gradient {
                kind: LinearGradientPosition {
                    start: Point::new(k.x0, k.y0),
                    end: Point::new(k.x1, k.y1),
                }
                .into(),
                stops: stops(list),
                extend: Extend::Pad,
                ..Default::default()
            }),
            Fill::Dots { paper, .. } | Fill::Lines { paper, .. } => {
                self.ctx.set_paint(paint(*paper))
            }
        }
        true
    }

    fn fill_shape(&mut self, r: Rect, radii: Radii, fill: &Fill) {
        let k = self.snap(r);
        if !self.set_fill(fill, k) {
            return;
        }
        if radii == [0.; 4] {
            self.ctx.fill_rect(&k)
        } else {
            let p = self.rounded(r, radii).to_path(0.1);
            self.ctx.fill_path(&p)
        }
        match fill {
            Fill::Dots { ink, step, size, .. } => self.dots(r, radii, *ink, *step, *size),
            Fill::Lines { ink, step, width, .. } => {
                self.clip(r, radii);
                let (h, w) = (self.hair(*width), r.w);
                let mut y = r.y + step - h;
                while y < r.bottom() {
                    self.rect(rect(r.x, y, w, h), *ink);
                    y += step
                }
                self.unclip();
            }
            _ => {}
        }
    }

    /// Diagonal stripes, as on a barrier. They go from the lower left to the upper right.
    pub fn stripes(&mut self, r: Rect, width: f32, paper: Rgba, ink: Rgba) {
        self.rect(r, paper);
        self.clip(r, [0.; 4]);
        let mut x = r.x - r.h;
        while x < r.right() {
            let mut stripe = BezPath::new();
            stripe.move_to((0., r.h as f64));
            stripe.line_to((r.h as f64, 0.));
            stripe.line_to(((r.h + width) as f64, 0.));
            stripe.line_to((width as f64, r.h as f64));
            stripe.close_path();
            self.path(&stripe, x, r.y, 1., &ink.into());
            x += width * 2.;
        }
        self.unclip();
    }

    /// Screentone: dots on a lattice turned by 45 degrees.
    pub fn dots(&mut self, r: Rect, radii: Radii, ink: Rgba, step: f32, size: f32) {
        self.clip(r, radii);
        let s = self.scale as f64;
        let (step, radius) = (step as f64 * s, size as f64 * s / 2.);
        let k = self.snap(r);
        let mut path = BezPath::new();
        let half = step / 2.;
        let (mut j, mut y) = ((k.y0 / half).floor() as i64, (k.y0 / half).floor() * half);
        while y < k.y1 + radius {
            let mut x = (k.x0 / step).floor() * step + if j % 2 == 0 { 0. } else { half };
            while x < k.x1 + radius {
                path.extend(vello_cpu::kurbo::Circle::new((x, y), radius).path_elements(0.15));
                x += step
            }
            j += 1;
            y += half;
        }
        self.ctx.set_paint(paint(ink));
        self.ctx.fill_path(&path);
        self.unclip();
    }

    fn shadow(&mut self, r: Rect, radii: Radii, s: &Shadow) {
        let k = self.scale;
        let radius = radii[0];
        if s.inset {
            let hole = self.snap(r.inset(s.spread).shift(s.x, s.y));
            let p = self.rounded(r, radii).to_path(0.1);
            self.ctx.set_paint(paint(s.color));
            self.ctx.fill_blurred_rounded_rect_in(
                &p,
                &hole,
                ((radius - s.spread).max(0.)) * k,
                s.blur * k / 2.,
                true,
            );
        } else if s.blur == 0. {
            self.fill_shape(
                r.grow(s.spread).shift(s.x, s.y),
                radii.map(|v| if v > 0. { v + s.spread } else { 0. }),
                &Fill::Solid(s.color),
            );
        } else {
            let b = self.snap(r.grow(s.spread).shift(s.x, s.y));
            self.ctx.set_paint(paint(s.color));
            self.ctx.fill_blurred_rounded_rect(
                &b,
                (radius + s.spread).max(0.) * k,
                s.blur * k / 2.,
            );
        }
    }

    /// A box: shadows, then the fill, lines along the edges, and the border.
    pub fn skin(&mut self, r: Rect, s: &Skin) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        for sh in s.shadows.iter().filter(|s| !s.inset) {
            self.shadow(r, s.radius, sh)
        }
        let line = if s.border.0 > 0. { self.hair(s.border.0) } else { 0. };
        // The border is painted as a larger box below the fill, unless the fill lets something through.
        let inner = r.inset(line);
        let inner_radii = s.radius.map(|v| (v - line).max(0.));
        if line > 0. && s.fill.is_opaque() && !matches!(s.border.1, Fill::None) {
            self.fill_shape(r, s.radius, &s.border.1);
            self.fill_shape(inner, inner_radii, &s.fill);
        } else {
            self.fill_shape(if line > 0. { inner } else { r }, inner_radii, &s.fill);
            if line > 0. {
                self.ring(r, s.radius, line, &s.border.1)
            }
        }
        for sh in s.shadows.iter().filter(|s| s.inset) {
            self.shadow(inner, inner_radii, sh)
        }
        for e in &s.edges {
            self.edge(r, e.at, e.top_left, e.bottom_right)
        }
        if let Some((h, list)) = &s.gloss {
            let g = rect(inner.x, inner.y, inner.w, (inner.h * h).round());
            let rr = inner_radii;
            self.fill_shape(g, [rr[0], rr[1], 0., 0.], &Fill::Down(list.clone()))
        }
    }

    /// The old way to make a box look raised: two light and two dark lines, one pixel wide.
    pub fn edge(&mut self, r: Rect, at: f32, tl: Rgba, br: Rgba) {
        let (r, l) = (r.inset(at), self.hair(1.));
        self.rect(rect(r.x, r.y, r.w - l, l), tl);
        self.rect(rect(r.x, r.y + l, l, r.h - l * 2.), tl);
        self.rect(rect(r.x, r.bottom() - l, r.w, l), br);
        self.rect(rect(r.right() - l, r.y, l, r.h - l), br);
    }

    /// An outline that lies inside of `r`.
    pub fn ring(&mut self, r: Rect, radii: Radii, width: f32, fill: &Fill) {
        let k = self.snap(r);
        if !self.set_fill(fill, k) {
            return;
        }
        let w = self.hair(width);
        let mut p = self.rounded(r, radii).to_path(0.1);
        p.extend(self.rounded(r.inset(w), radii.map(|v| (v - w).max(0.))).to_path(0.1));
        self.ctx.set_fill_rule(Rule::EvenOdd);
        self.ctx.fill_path(&p);
        self.ctx.set_fill_rule(Rule::NonZero);
    }
    pub fn dashed(&mut self, r: Rect, radius: f32, width: f32, dash: [f32; 2], c: Rgba) {
        let s = self.scale as f64;
        let w = self.hair(width);
        let p = self.rounded(r.inset(w / 2.), [radius - w / 2.; 4]).to_path(0.1);
        self.ctx.set_paint(paint(c));
        self.ctx.set_stroke(
            Stroke::new(w as f64 * s)
                .with_dashes(0., dash.map(|d| d as f64 * s))
                .with_caps(Cap::Butt),
        );
        self.ctx.stroke_path(&p);
    }

    pub fn clip(&mut self, r: Rect, radii: Radii) {
        let p = if radii == [0.; 4] {
            self.snap(r).to_path(0.1)
        } else {
            self.rounded(r, radii).to_path(0.1)
        };
        self.ctx.push_clip_path(&p);
    }
    pub fn unclip(&mut self) {
        self.ctx.pop_clip();
    }
    pub fn fade(&mut self, opacity: f32) {
        self.ctx.push_opacity_layer(opacity);
    }
    pub fn unfade(&mut self) {
        self.ctx.pop_layer();
    }

    /// A path in its own units, moved to `x`, `y` and enlarged by `k`.
    pub fn path(&mut self, p: &BezPath, x: f32, y: f32, k: f32, fill: &Fill) {
        let s = self.scale as f64;
        let t = Affine::translate(((x as f64) * s, (y as f64) * s)) * Affine::scale(k as f64 * s);
        let q = t * p.clone();
        let b = q.bounding_box();
        if self.set_fill(fill, b) {
            self.ctx.fill_path(&q)
        }
    }
    pub fn stroke(&mut self, p: &BezPath, x: f32, y: f32, k: f32, width: f32, c: Rgba) {
        let s = self.scale as f64;
        let t = Affine::translate(((x as f64) * s, (y as f64) * s)) * Affine::scale(k as f64 * s);
        self.ctx.set_paint(paint(c));
        self.ctx
            .set_stroke(Stroke::new(width as f64 * s).with_caps(Cap::Round).with_join(Join::Round));
        self.ctx.stroke_path(&(t * p.clone()));
    }
    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, inner: Rgba, outer: Rgba) {
        let s = self.scale;
        let c = Point::new((cx * s) as f64, (cy * s) as f64);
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
        let metadata = PixelMetadata::new(ImageAlphaType::Alpha, true);
        let picture = Pixmap::from_parts(rgba.to_vec(), w, h, metadata);
        self.stamp(r, &Arc::new(picture), smooth);
    }

    /// Something that was drawn before.
    pub fn stamp(&mut self, r: Rect, picture: &Arc<Pixmap>, smooth: bool) {
        let (w, h) = (picture.width(), picture.height());
        let k = self.snap(r);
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
        self.ctx.set_aliasing_threshold(if on { Some(128) } else { None });
    }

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
        if self.jagged || f.face.is_pixel() {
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

//! Boxes with a skin: fills, patterns, shadows and borders.

use vello_cpu::kurbo::{BezPath, Cap, Point, Rect as KRect, Shape, Stroke};
use vello_cpu::peniko::{Extend, Fill as Rule, Gradient, LinearGradientPosition};

use super::{Canvas, Radii, Rect, paint, rect, stops};
use crate::skin::{Fill, Rgba, Shadow, Skin};

impl Canvas {
    pub(super) fn set_fill(&mut self, fill: &Fill, k: KRect) -> bool {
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
}

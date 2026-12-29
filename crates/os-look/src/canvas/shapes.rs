//! Shapes of any form: paths, lines along them, and glows.

use std::hash::Hash;

use vello_cpu::kurbo::{Affine, BezPath, Cap, Join, Point, Shape, Stroke};
use vello_cpu::peniko::{Extend, Gradient, RadialGradientPosition};

use super::changed::{hash_all, hash_fill, hash_path};
use super::{Canvas, paint, stops};
use crate::skin::{Fill, Rgba};

impl Canvas {
    /// A path in its own units, moved to `x`, `y` and enlarged by `k`.
    pub fn path(&mut self, p: &BezPath, x: f32, y: f32, k: f32, fill: &Fill) {
        let q = self.placed(p, x, y, k);
        let b = q.bounding_box();
        let look = |it: &mut _| {
            hash_path(&q, it);
            hash_fill(fill, it);
        };
        if self.changed.wants("path", b.inflate(1., 1.), look) && self.set_fill(fill, b) {
            self.ctx.fill_path(&q)
        }
    }

    pub fn stroke(&mut self, p: &BezPath, x: f32, y: f32, k: f32, width: f32, c: Rgba) {
        let q = self.placed(p, x, y, k);
        let width = width as f64 * self.scale as f64;
        let place = q.bounding_box().inflate(width + 1., width + 1.);
        let look = |it: &mut _| {
            hash_path(&q, it);
            (width.to_bits(), c).hash(it);
        };
        if !self.changed.wants("stroke", place, look) {
            return;
        }
        self.ctx.set_paint(paint(c));
        self.ctx.set_stroke(Stroke::new(width).with_caps(Cap::Round).with_join(Join::Round));
        self.ctx.stroke_path(&q);
    }

    fn placed(&self, p: &BezPath, x: f32, y: f32, k: f32) -> BezPath {
        let s = self.scale as f64;
        Affine::translate(((x as f64) * s, (y as f64) * s))
            * Affine::scale(k as f64 * s)
            * p.clone()
    }

    pub fn glow(&mut self, cx: f32, cy: f32, radius: f32, inner: Rgba, outer: Rgba) {
        let look = |it: &mut _| {
            hash_all(&[cx, cy, radius], it);
            (inner, outer).hash(it);
        };
        let sheet = self.sheet();
        if !self.changed.wants("glow", sheet, look) {
            return;
        }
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
        self.ctx.fill_rect(&sheet);
    }
}

//! Antialiased shapes. How much a shape covers a pixel follows from the distance between the
//! pixel's middle and the shape's edge.

use os_core::theme::{Color, SoftShadow};

use super::Canvas;
use super::color::{Fill, Paint, mix, parts_of_256};
use crate::ui::rect::{FineRect, Rect};

/// A box with round corners, in screen pixels.
#[derive(Clone, Copy)]
struct Shape {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
}

impl Shape {
    fn new(area: Rect, radius: f32) -> Self {
        let (left, top) = (area.x as f32, area.y as f32);
        let (right, bottom) = (area.right() as f32, area.bottom() as f32);
        let largest = (area.w.min(area.h) as f32 / 2.0).max(0.5);
        Shape { left, top, right, bottom, radius: radius.clamp(0.5, largest) }
    }

    fn inset(self, by: f32) -> Self {
        Shape {
            left: self.left + by,
            top: self.top + by,
            right: self.right - by,
            bottom: self.bottom - by,
            radius: (self.radius - by).max(0.5),
        }
    }

    /// The way from the straight part of the box to a point: 0 beside the middle of an edge.
    fn past_corner(&self, x: f32, y: f32) -> (f32, f32) {
        let beyond = |at: f32, from: f32, to: f32| at - at.max(from).min(to);
        (
            beyond(x, self.left + self.radius, self.right - self.radius),
            beyond(y, self.top + self.radius, self.bottom - self.radius),
        )
    }

    /// The share of the pixel around a point that is inside.
    fn coverage(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = self.past_corner(x, y);
        (self.radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0)
    }

    /// How far along the outline a point is, clockwise from the top left.
    fn along(&self, x: f32, y: f32) -> f32 {
        let (dx, dy) = self.past_corner(x, y);
        let radius = self.radius;
        let (w, h) = (self.right - self.left - radius * 2.0, self.bottom - self.top - radius * 2.0);
        let quarter = radius * std::f32::consts::FRAC_PI_2;
        let (from_left, from_top) = (x - self.left - radius, y - self.top - radius);
        match (dx > 0.0, dy > 0.0) {
            _ if dx == 0.0 && dy <= 0.0 => from_left,
            _ if dx == 0.0 => w + h + quarter * 2.0 + (w - from_left),
            (true, false) if dy == 0.0 => w + quarter + from_top,
            (false, _) if dy == 0.0 => w * 2.0 + h + quarter * 3.0 + (h - from_top),
            (true, false) => w + radius * dx.atan2(-dy),
            (true, true) => w + quarter + h + radius * dy.atan2(dx),
            (false, true) => w * 2.0 + quarter * 2.0 + h + radius * (-dx).atan2(dy),
            (false, false) => (w + h) * 2.0 + quarter * 3.0 + radius * (-dy).atan2(-dx),
        }
    }

    fn outline_length(&self) -> f32 {
        let (w, h) = (self.right - self.left, self.bottom - self.top);
        (w + h) * 2.0 - self.radius * (8.0 - std::f32::consts::TAU)
    }
}

impl Canvas {
    pub fn fill_round(&mut self, rect: impl Into<FineRect>, radius: f32, fill: Fill) {
        let rect = rect.into();
        let shape = Shape::new(rect.to_pixels(self.scale), radius * self.scale as f32);
        self.paint(self.on_screen(rect), shape, 0.0, fill, |x, y| shape.coverage(x, y));
    }

    /// Rounded at the top only, for title bars.
    pub fn fill_top(&mut self, rect: impl Into<FineRect>, radius: f32, fill: Fill) {
        let rect = rect.into();
        let longer = FineRect { h: rect.h + radius, ..rect };
        let shape = Shape::new(longer.to_pixels(self.scale), radius * self.scale as f32);
        self.paint(self.on_screen(rect), shape, 0.0, fill, |x, y| shape.coverage(x, y));
    }

    /// An outline inside the edge of `rect`.
    pub fn ring(
        &mut self,
        rect: impl Into<FineRect>,
        radius: f32,
        width: f32,
        color: Color,
        alpha: f32,
    ) {
        let (rect, scale) = (rect.into(), self.scale as f32);
        let outer = Shape::new(rect.to_pixels(self.scale), radius * scale);
        let inner = outer.inset(width * scale);
        let fill = Fill { alpha, ..Fill::solid(color) };
        self.paint(self.on_screen(rect), outer, width * scale, fill, |x, y| {
            outer.coverage(x, y) * (1.0 - inner.coverage(x, y))
        });
    }

    /// An outline of dashes that go around the corners evenly.
    pub fn dashed_ring(
        &mut self,
        rect: impl Into<FineRect>,
        radius: f32,
        width: f32,
        color: Color,
    ) {
        let (rect, scale) = (rect.into(), self.scale as f32);
        let outer = Shape::new(rect.to_pixels(self.scale), radius * scale);
        let inner = outer.inset(width * scale);
        let count = (outer.outline_length() / (4.5 * scale)).round().max(1.0);
        let period = outer.outline_length() / count;
        let half_dash = period * 0.3;
        let area = self.on_screen(rect);
        self.paint(area, outer, f32::INFINITY, Fill::solid(color), |x, y| {
            let edge = outer.coverage(x, y) * (1.0 - inner.coverage(x, y));
            if edge == 0.0 {
                return 0.0;
            }
            let from_middle = (outer.along(x, y).rem_euclid(period) - period / 2.0).abs();
            edge * (half_dash + 0.5 - from_middle).clamp(0.0, 1.0)
        });
    }

    /// Paints the part of a shape that is inside `area`. `line` is how far the coverage goes on
    /// changing from the edge inwards. Further in, and between the corners, all pixels of a row
    /// are covered equally, which makes large boxes fast.
    fn paint(
        &mut self,
        area: Rect,
        shape: Shape,
        line: f32,
        fill: Fill,
        coverage: impl Fn(f32, f32) -> f32,
    ) {
        if area.w == 0 {
            return;
        }
        let middle = (shape.left + shape.right) / 2.0;
        let column = |at: f32| ((at.ceil() as i32) - area.x).clamp(0, area.w) as usize;
        let sides = |width: f32| {
            let (left, right) = (shape.left + width + 1.0, shape.right - width - 1.0);
            (column(left.min(middle)), column(right.max(middle)))
        };
        let (at_corner, at_edge) = (sides(shape.radius + line), sides(line));
        let backdrop = self.backdrop.clone();
        let width = (self.width * self.scale) as usize;

        for (y, row) in self.rows(area) {
            let center = y as f32 + 0.5;
            let from_end = (center - shape.top).min(shape.bottom - center);
            let (from, to) = if from_end > shape.radius + line { at_edge } else { at_corner };
            let down = (center - shape.top) / (shape.bottom - shape.top);
            let start = y as usize * width + area.x as usize;
            let paint = Paint::new(&fill, down, &backdrop, start);
            for index in (0..from).chain(to..row.len()) {
                let covered = coverage((area.x + index as i32) as f32 + 0.5, center);
                if covered > 0.0 {
                    paint.over(&mut row[index..=index], index, covered);
                }
            }
            let covered = coverage(middle, center);
            if from < to && covered > 0.0 {
                paint.over(&mut row[from..to], from, covered);
            }
        }
    }

    /// The blurred shadow of a window. The part that the window will cover is left out.
    pub fn soft_shadow(&mut self, rect: Rect, radius: i32, color: Color, shadow: SoftShadow) {
        if shadow.opacity == 0 {
            return;
        }
        let scale = self.scale as f32;
        let blur = f32::from(shadow.blur).max(1.0);
        let below = Rect { y: rect.y + i32::from(shadow.y), ..rect };
        let area = self.on_screen(below.inset(-i32::from(shadow.blur)));
        let shape = Shape::new(
            FineRect::from(below).to_pixels(self.scale),
            // Softer than the corners of the window itself.
            (radius + 4) as f32 * scale,
        );
        let covered = FineRect::from(rect).to_pixels(self.scale);
        let corner = (radius as f32 * scale).ceil() as i32;

        let amount = |dx: f32, dy: f32| {
            let inside = dx.max(dy).min(0.0);
            let distance = dx.max(0.0).hypot(dy.max(0.0)) + inside - shape.radius;
            let strength = (0.62 - distance / scale / blur).clamp(0.0, 1.0);
            parts_of_256(strength * strength * f32::from(shadow.opacity) / 100.0)
        };
        let past =
            |at: f32, from: f32, to: f32| (from + shape.radius - at).max(at + shape.radius - to);
        let across: Vec<f32> =
            (area.x..area.right()).map(|x| past(x as f32 + 0.5, shape.left, shape.right)).collect();
        // Beside the straight part of the window every row is the same.
        let beside: Vec<u32> = across.iter().map(|dx| amount(*dx, f32::NEG_INFINITY)).collect();
        let mut around_corner = beside.clone();
        for (y, row) in self.rows(area) {
            let dy = past(y as f32 + 0.5, shape.top, shape.bottom);
            let mut amounts = &beside;
            if dy > 0.0 {
                let between_corners = amount(f32::NEG_INFINITY, dy);
                for (amount_here, dx) in around_corner.iter_mut().zip(&across) {
                    *amount_here = if *dx > 0.0 { amount(*dx, dy) } else { between_corners };
                }
                amounts = &around_corner;
            }
            let near_corner = y < covered.y + corner || y >= covered.bottom() - corner;
            let inset = if near_corner { corner } else { 0 };
            let is_covered = y >= covered.y && y < covered.bottom();
            let column = |x: i32| (x - area.x).clamp(0, area.w) as usize;
            let (hidden_from, hidden_to) = if is_covered {
                (column(covered.x + inset), column(covered.right() - inset))
            } else {
                (0, 0)
            };
            for visible in [0..hidden_from, hidden_to..row.len()] {
                for (pixel, amount) in row[visible.clone()].iter_mut().zip(&amounts[visible]) {
                    *pixel = mix(*pixel, color.0, *amount);
                }
            }
        }
    }
}

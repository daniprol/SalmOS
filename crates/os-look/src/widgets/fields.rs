//! Text fields, the caret, selects and scrollbars.

use vello_cpu::kurbo::BezPath;

use super::*;
use crate::canvas::*;
use crate::skin::*;
use crate::theme::*;

impl Ui<'_> {
    pub fn field(&mut self, r: Rect, text: &str, hint: &str, focused: bool) {
        let t = self.t;
        let s = t.field.get(if focused { State::On } else { State::Normal }).clone();
        self.c.skin(r, &s);
        if focused && t.family == Family::Contrast {
            self.focus(r, 4.)
        }
        let q = rect(r.x + t.field_pad + s.border.0.min(1.), r.y, r.w - t.field_pad * 2., r.h);
        let end = if text.is_empty() {
            if focused {
                let e = q.x - 1.;
                self.c.label_cut(rect(q.x + 4., q.y, q.w - 4., q.h), hint, t.body, t.dim, 0.);
                e
            } else {
                self.c.label_cut(q, hint, t.body, t.dim, 0.);
                q.x
            }
        } else {
            self.c.label_cut(q, text, t.body, s.ink, 0.);
            q.x + self.c.measure(text, t.body).min(q.w)
        };
        if focused {
            self.caret(end + 1., r)
        }
    }

    pub fn caret(&mut self, x: f32, line: Rect) {
        let h = (self.t.body.size * 1.25).round();
        let w = if self.t.stroke > 2. { 2. } else { 1. };
        let col = if self.t.arrows || self.is(Family::Mac) || self.is(Family::Breeze) {
            self.t.text
        } else {
            self.t.accent
        };
        self.c.rect(rect(x.round(), (line.y + (line.h - h) / 2.).round(), w, h), col)
    }

    pub fn select(&mut self, r: Rect, value: &str, open: bool) {
        let t = self.t;
        let classic = t.arrows;
        let st = if open { State::On } else { State::Normal };
        let s = if classic {
            t.field.normal.clone()
        } else {
            t.button.get(if open && t.button.on.is_some() { st } else { State::Normal }).clone()
        };
        self.c.skin(r, &s);
        let q = rect(r.x + t.field_pad + 2., r.y, r.w - t.field_pad * 2. - 20., r.h);
        self.c.label_cut(q, value, t.body, t.text, 0.);
        if classic {
            let e = if t.family == Family::Win95 { 2. } else { 1. };
            let b = rect(r.right() - e - 17., r.y + e, 17., r.h - e * 2.);
            if t.family == Family::Win95 {
                self.c.skin(b, &t.button.normal)
            } else {
                self.c.skin(b.inset(1.), &t.scroll_thumb)
            }
            self.arrow(b, 0, t.scroll_thumb.ink)
        } else if t.family == Family::Mac {
            let b = rect(r.right() - 18., r.y, 18., r.h);
            self.c.skin(
                b,
                &Skin { shadows: vec![], radius: [0., 4., 4., 0.], ..t.primary.normal.clone() },
            );
            for (n, d) in [("chevron-up", -3.5), ("chevron-down", 3.5)] {
                line_icon(self.c, t, n, b.x + 4., b.y + (b.h - 10.) / 2. + d, 10., WHITE)
            }
        } else {
            line_icon(
                self.c,
                t,
                "chevron-down",
                r.right() - t.field_pad - 14.,
                (r.y + (r.h - 14.) / 2.).round(),
                14.,
                t.dim,
            )
        }
    }

    /// A small solid arrow. `turn`: 0 down, 1 up, 2 left, 3 right.
    pub fn arrow(&mut self, r: Rect, turn: u8, ink: Rgba) {
        if self.t.family == Family::Xp {
            let (cx, cy) = ((r.x + r.w / 2.).round() - 0.5, (r.y + r.h / 2.).round());
            let d = match turn {
                0 => "M-3.500 -1.500L0 2L3.500 -1.500",
                1 => "M-3.500 1.500L0 -2L3.500 1.500",
                2 => "M1.500 -3.500L-2 0L1.500 3.500",
                _ => "M-1.500 -3.500L2 0L-1.500 3.500",
            };
            return self.c.stroke(&BezPath::from_svg(d).unwrap(), cx, cy, 1., 1.9, ink);
        }
        let (cx, cy) = ((r.x + r.w / 2.).floor(), (r.y + r.h / 2.).floor());
        for i in 0..4 {
            let i = i as f32;
            let w = 7. - i * 2.;
            let q = match turn {
                0 => rect(cx - 3. + i, cy - 2. + i, w, 1.),
                1 => rect(cx - 3. + i, cy + 1. - i, w, 1.),
                2 => rect(cx + 1. - i, cy - 3. + i, 1., w),
                _ => rect(cx - 2. + i, cy - 3. + i, 1., w),
            };
            self.c.rect(q, ink)
        }
    }

    /// A scrollbar: where the seen part starts and how much of the whole it is.
    pub fn scrollbar(&mut self, r: Rect, start: f32, share: f32) {
        let t = self.t;
        let ends = if t.arrows { r.w } else { 0. };
        let run = r.h - ends * 2.;
        let (y, h) = (r.y + ends + run * start, (run * share).max(24.).round());
        if t.arrows {
            if t.family == Family::Win95 {
                self.c.skin(r, &Skin { fill: Fill::Solid(hex(0xdfdfdf)), ..t.scroll.clone() })
            } else {
                self.c.skin(r, &t.scroll)
            }
            for (i, y) in [r.y, r.bottom() - ends].into_iter().enumerate() {
                let b = rect(r.x, y, r.w, ends);
                let b2 = if t.family == Family::Xp { b.inset(1.) } else { b };
                self.c.skin(b2, &t.scroll_thumb);
                self.arrow(b, 1 - i as u8, t.scroll_thumb.ink)
            }
            let b = rect(r.x, y.round(), r.w, h);
            let b = if t.family == Family::Xp { rect(b.x + 1., b.y, b.w - 2., b.h) } else { b };
            self.c.skin(b, &t.scroll_thumb);
            if t.family == Family::Xp {
                for i in 0..4 {
                    let gy = (b.y + b.h / 2.).round() - 4. + i as f32 * 2.;
                    self.c.rect(rect(b.x + 4., gy, 6., 1.), WHITE);
                    self.c.rect(rect(b.x + 5., gy + 1., 6., 1.), hex(0x8caaf0))
                }
            }
        } else {
            let n = if matches!(t.family, Family::Pop | Family::Manga | Family::Contrast) {
                7.
            } else {
                6.
            };
            self.c.skin(rect(r.right() - n - 3., y.round() + 3., n, h - 6.), &t.scroll_thumb)
        }
    }
}

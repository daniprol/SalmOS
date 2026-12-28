//! Text fields, the caret, selects and scrollbars.

use crate::icons::path;

use super::*;
use crate::canvas::*;
use crate::skin::*;
use crate::theme::*;

impl Theme {
    /// Selected letters. Where a chosen row is only a little darker than its list, that would be too
    /// little for a few letters.
    pub fn marked(&self) -> Skin {
        let look = self.select.clone().round(0.0).flat();
        match (&self.view, self.family) {
            (Fill::Solid(ground), Family::Shadcn) => {
                Skin { fill: Fill::Solid(self.accent.mix(*ground, 0.8)), ..look }
            }
            _ => look,
        }
    }
}

impl Ui<'_> {
    /// The box of an input. Its text comes on top.
    pub fn field(&mut self, r: Rect, focused: bool) {
        let state = if focused { State::On } else { State::Normal };
        self.canvas.skin(r, self.theme.field.get(state));
        if focused && self.is(Family::Contrast) {
            self.focus(r, 4.);
        }
    }

    /// `r` is one pixel wide. Themes with thick lines have a thicker caret.
    pub fn caret(&mut self, r: Rect) {
        let t = self.theme;
        let color = if t.is_classic() || matches!(t.family, Family::Mac | Family::Breeze) {
            t.text
        } else {
            t.accent
        };
        self.canvas.rect(rect(r.x, r.y, self.canvas.hair(t.line_w()), r.h), color);
    }

    pub fn select(&mut self, r: Rect, value: &str, open: bool) {
        let t = self.theme;
        let classic = t.arrows;
        let st = if open { State::On } else { State::Normal };
        let s = if classic {
            t.field.normal.clone()
        } else {
            t.button.get(if open && t.button.on.is_some() { st } else { State::Normal }).clone()
        };
        self.canvas.skin(r, &s);
        let q =
            rect(r.x + t.field_pad + 2., r.y, r.w - t.field_pad * 2. - t.control_size(20.), r.h);
        self.canvas.label_cut(q, value, t.body, t.text, 0.);
        if classic {
            let e = if t.family == Family::Win95 { 2. } else { 1. };
            let w = t.control_size(17.);
            let b = rect(r.right() - e - w, r.y + e, w, r.h - e * 2.);
            if t.family == Family::Win95 {
                self.canvas.skin(b, &t.button.normal)
            } else {
                self.canvas.skin(b.inset(1.), &t.scroll_thumb)
            }
            self.arrow(b, 0, t.scroll_thumb.ink)
        } else if t.family == Family::Mac {
            let (w, icon) = (t.control_size(18.), t.control_size(10.));
            let b = rect(r.right() - w, r.y, w, r.h);
            self.canvas.skin(
                b,
                &Skin { shadows: vec![], radius: [0., 4., 4., 0.], ..t.primary.normal.clone() },
            );
            for (n, d) in [("chevron-up", -0.35), ("chevron-down", 0.35)] {
                let (x, y) = (b.x + (w - icon) / 2., b.y + (b.h - icon) / 2. + d * icon);
                line_icon(self.canvas, t, n, x, y, icon, WHITE)
            }
        } else {
            let icon = t.control_size(14.);
            let (x, y) = (r.right() - t.field_pad - icon, (r.y + (r.h - icon) / 2.).round());
            line_icon(self.canvas, t, "chevron-down", x, y, icon, t.dim)
        }
    }

    /// A small solid arrow. `turn`: 0 down, 1 up, 2 left, 3 right.
    pub fn arrow(&mut self, r: Rect, turn: u8, ink: Rgba) {
        let k = self.theme.sizes.controls;
        if self.theme.family == Family::Xp {
            let (cx, cy) = ((r.x + r.w / 2.).round() - 0.5, (r.y + r.h / 2.).round());
            let d = match turn {
                0 => "M-3.500 -1.500L0 2L3.500 -1.500",
                1 => "M-3.500 1.500L0 -2L3.500 1.500",
                2 => "M1.500 -3.500L-2 0L1.500 3.500",
                _ => "M-1.500 -3.500L2 0L-1.500 3.500",
            };
            return self.canvas.stroke(&path(d), cx, cy, k, 1.9 * k, ink);
        }
        let (cx, cy) = ((r.x + r.w / 2.).floor(), (r.y + r.h / 2.).floor());
        let at = |x: f32, y: f32, w: f32, h: f32| rect(cx + x * k, cy + y * k, w * k, h * k);
        for i in 0..4 {
            let i = i as f32;
            let w = 7. - i * 2.;
            let q = match turn {
                0 => at(i - 3., i - 2., w, 1.),
                1 => at(i - 3., 1. - i, w, 1.),
                2 => at(1. - i, i - 3., 1., w),
                _ => at(i - 2., i - 3., 1., w),
            };
            self.canvas.rect(q, ink)
        }
    }

    /// A scrollbar: where the seen part starts and how much of the whole it is.
    pub fn scrollbar(&mut self, r: Rect, start: f32, share: f32) {
        let t = self.theme;
        let ends = if t.arrows { r.w } else { 0. };
        let run = r.h - ends * 2.;
        let (y, h) = (r.y + ends + run * start, (run * share).max(24.).round());
        if t.arrows {
            if t.family == Family::Win95 {
                self.canvas.skin(r, &Skin { fill: Fill::Solid(hex(0xdfdfdf)), ..t.scroll.clone() })
            } else {
                self.canvas.skin(r, &t.scroll)
            }
            for (i, y) in [r.y, r.bottom() - ends].into_iter().enumerate() {
                let b = rect(r.x, y, r.w, ends);
                let b2 = if t.family == Family::Xp { b.inset(1.) } else { b };
                self.canvas.skin(b2, &t.scroll_thumb);
                self.arrow(b, 1 - i as u8, t.scroll_thumb.ink)
            }
            let b = rect(r.x, y.round(), r.w, h);
            let b = if t.family == Family::Xp { rect(b.x + 1., b.y, b.w - 2., b.h) } else { b };
            self.canvas.skin(b, &t.scroll_thumb);
            if t.family == Family::Xp {
                for i in 0..4 {
                    let gy = (b.y + b.h / 2.).round() - 4. + i as f32 * 2.;
                    self.canvas.rect(rect(b.x + 4., gy, 6., 1.), WHITE);
                    self.canvas.rect(rect(b.x + 5., gy + 1., 6., 1.), hex(0x8caaf0))
                }
            }
        } else {
            let n = if matches!(t.family, Family::Pop | Family::Manga | Family::Contrast) {
                7.
            } else {
                6.
            };
            self.canvas.skin(rect(r.right() - n - 3., y.round() + 3., n, h - 6.), &t.scroll_thumb)
        }
    }
}

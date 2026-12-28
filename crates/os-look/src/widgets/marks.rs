//! Checkboxes, radio buttons, sliders and progress bars.

use crate::icons::path;

use super::*;
use crate::canvas::*;
use crate::skin::*;
use crate::theme::*;

impl Ui<'_> {
    pub fn checkbox(&mut self, r: Rect, label: &str, on: bool, done: bool) {
        let t = self.theme;
        let n = t.check;
        let b = rect(r.x, (r.y + (r.h - n) / 2.).round(), n, n);
        let s = t.check_box.get(if on { State::On } else { State::Normal }).clone();
        self.canvas.skin(b, &s);
        if on {
            self.tick(b, s.ink)
        }
        let q = rect(b.right() + t.check_gap(), r.y, r.right() - b.right() - t.check_gap(), r.h);
        let ink = if done && on { t.dim } else { t.text };
        let w = self.canvas.measure(label, t.body).min(q.w);
        self.canvas.label_cut(q, label, t.body, ink, 0.);
        if done && on {
            let y = (r.y + r.h / 2.).round() + if t.family == Family::Win95 { 0. } else { 0.5 };
            self.canvas.rect(rect(q.x, y, w, if t.stroke > 2. { 1.5 } else { 1. }), ink)
        }
    }

    pub(super) fn tick(&mut self, b: Rect, ink: Rgba) {
        if self.is(Family::Win95) {
            let k = b.w / 13.;
            for i in 0..7 {
                let y = if i < 3 { i } else { 4 - i };
                let (x, y) = ((3 + i) as f32 * k, (5 + y) as f32 * k);
                self.canvas.rect(rect(b.x + x, b.y + y, k, 3. * k), ink)
            }
            return;
        }
        let p = path("M.24 .52L.43 .70L.77 .31");
        let w = match self.theme.family {
            Family::Xp => 2.4,
            Family::Pop | Family::Manga | Family::Contrast => 2.8,
            Family::Material => 2.1,
            _ => 1.8,
        };
        self.canvas.stroke(&p, b.x, b.y, b.w, w, ink)
    }

    pub fn radio(&mut self, r: Rect, label: &str, on: bool) {
        let t = self.theme;
        let n = t.check;
        let b = rect(r.x, (r.y + (r.h - n) / 2.).round(), n, n);
        let s = t.radio.get(if on { State::On } else { State::Normal }).clone();
        if t.family == Family::Win95 {
            // four arcs, two pixels thick
            let (cx, cy, k) = (b.x + n / 2., b.y + n / 2., n / 2.);
            self.canvas.sharp(true);
            for (rad, a, z) in [(k, hex(0x808080), WHITE), (k - 1., BLACK, hex(0xdfdfdf))] {
                self.dot(cx, cy, rad, &Fill::Diagonal(vec![(0., a), (0.5, a), (0.501, z), (1., z)]))
            }
            self.dot(cx, cy, k - 2., &WHITE.into());
            if on {
                self.dot(cx, cy, 2.2 * n / 13., &BLACK.into())
            }
            self.canvas.sharp(false);
        } else {
            self.canvas.skin(b, &s);
            if on {
                self.dot(
                    b.x + n / 2.,
                    b.y + n / 2.,
                    n * match t.family {
                        Family::Material => 0.26,
                        Family::Xp => 0.21,
                        Family::Mac => 0.17,
                        _ => 0.23,
                    },
                    &s.ink.into(),
                )
            }
        }
        self.canvas.label_cut(
            rect(b.right() + t.check_gap(), r.y, r.right() - b.right() - t.check_gap(), r.h),
            label,
            t.body,
            t.text,
            0.,
        );
    }

    pub fn slider(&mut self, r: Rect, at: f32) {
        let t = self.theme;
        let cy = (r.y + r.h / 2.).round();
        let thick = t.control_size(match t.family {
            Family::Pop | Family::Manga => 10.,
            Family::Breeze | Family::Shadcn | Family::Upstream => 6.,
            _ => 4.,
        });
        let track = rect(r.x, cy - thick / 2., r.w, thick);
        self.canvas.skin(track, &t.track);
        let thumb_w = t.slider_thumb();
        let x = r.x + thumb_w / 2. + (r.w - thumb_w) * at;
        if !matches!(t.fill.fill, Fill::None) {
            self.canvas.skin(rect(track.x, track.y, x - track.x, thick), &t.fill)
        }
        let n = match t.family {
            Family::Win95 | Family::Xp => (11., 21.),
            Family::Shadcn | Family::Mac | Family::Upstream => (16., 16.),
            _ => (18., 18.),
        };
        let n = (t.control_size(n.0), t.control_size(n.1));
        self.canvas
            .skin(rect((x - n.0 / 2.).round(), (cy - n.1 / 2.).round(), n.0, n.1), &t.thumb.normal);
    }

    pub fn progress(&mut self, r: Rect, at: f32) {
        let t = self.theme;
        self.canvas.skin(r, &t.progress);
        let pad = match t.family {
            Family::Win95 => 2.,
            Family::Xp => 3.,
            Family::Contrast => 4.,
            Family::Pop | Family::Manga => 0.,
            _ => t.progress.border.0,
        };
        let q = r.inset(pad);
        let w = (q.w * at).round();
        if t.blocks {
            let (b, g) = if t.family == Family::Xp { (8., 2.) } else { (9., 2.) };
            let n = (w / (b + g)).round() as i32;
            for i in 0..n {
                let x = q.x + i as f32 * (b + g);
                if x + b <= q.right() + 1. {
                    self.canvas.skin(rect(x, q.y, b.min(q.right() - x), q.h), &t.bar_fill)
                }
            }
        } else if w > 0. {
            self.canvas.skin(rect(q.x, q.y, w.max(q.h), q.h), &t.bar_fill)
        }
    }
}

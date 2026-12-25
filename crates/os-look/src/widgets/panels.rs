//! What holds other things: groups, rows of lists, table heads, menus, tooltips and toolbars.

use super::*;
use crate::canvas::*;
use crate::icons::picture;
use crate::skin::*;
use crate::text::Font;
use crate::theme::*;

impl Ui<'_> {
    /// A frame with a name. Returns the room inside.
    pub fn group(&mut self, r: Rect, name: &str) -> Rect {
        let t = self.t;
        let classic = t.arrows || t.family == Family::Manga;
        if classic {
            let f = if t.family == Family::Manga { t.strong } else { t.body };
            let half = (f.size * 0.6).round();
            let q = rect(r.x, r.y + half, r.w, r.h - half);
            let w = self.c.measure(name, f);
            let (from, to) = (r.x + 9., r.x + 17. + w); // the frame stops for the name
            for part in [
                rect(r.x - 2., r.y, from - r.x + 2., half * 2.),
                rect(to, r.y, r.right() - to + 6., half * 2.),
                rect(r.x - 2., r.y + half * 2., r.w + 8., r.h),
            ] {
                self.c.clip(part, [0.; 4]);
                if t.family == Family::Win95 {
                    self.c.ring(
                        rect(q.x + 1., q.y + 1., q.w - 1., q.h - 1.),
                        [0.; 4],
                        1.,
                        &WHITE.into(),
                    );
                    self.c.ring(
                        rect(q.x, q.y, q.w - 1., q.h - 1.),
                        [0.; 4],
                        1.,
                        &hex(0x808080).into(),
                    )
                } else {
                    self.c.skin(q, &Skin { fill: Fill::None, ..t.group.clone() })
                }
                self.c.unclip()
            }
            let b = rect(from, r.y, w + 8., half * 2.);
            self.c.label(rect(b.x + 4., b.y, w, b.h), name, f, t.group.ink, 0.);
            let q = q.inset(t.pad);
            rect(q.x, q.y + 4., q.w, q.h - 4.)
        } else {
            let (small, h) = (
                if t.family == Family::Mac { t.small } else { t.strong },
                if t.family == Family::Mac { 18. } else { 26. },
            );
            self.c.label(
                rect(r.x + if t.family == Family::Mac { 2. } else { 0. }, r.y, r.w, h - 4.),
                name,
                small,
                t.text,
                0.,
            );
            let q = rect(r.x, r.y + h, r.w, r.h - h);
            self.c.skin(q, &t.group);
            q.inset(t.pad)
        }
    }

    pub fn row_back(&mut self, r: Rect, on: bool, hover: bool) -> Rgba {
        let t = self.t;
        if on {
            let s = if self.front { &t.select } else { &t.select_off };
            self.c.skin(r, s);
            s.ink
        } else {
            if hover && !matches!(t.hover.fill, Fill::None) {
                self.c.skin(r, &t.hover)
            }
            t.text
        }
    }

    pub fn head(&mut self, r: Rect, cells: &[(&str, f32, f32)]) {
        let t = self.t;
        let mut x = r.x;
        let f = match t.family {
            Family::Mac => t.small,
            Family::Shadcn | Family::Material => t.control.track(0.),
            Family::Pop | Family::Manga | Family::Contrast | Family::Breeze => t.strong,
            _ => t.body,
        };
        let f = Font { size: if t.family == Family::Shadcn { 12.5 } else { f.size }, ..f };
        if t.family != Family::Win95 {
            self.c.skin(r, &t.head)
        }
        for (i, (name, w, align)) in cells.iter().enumerate() {
            let b = rect(x, r.y, *w, r.h);
            if t.family == Family::Win95 {
                self.c.skin(b, &t.head)
            }
            self.c.label_cut(rect(b.x + 8., b.y, b.w - 16., b.h), name, f, t.head.ink, *align);
            if i + 1 < cells.len() && matches!(t.family, Family::Mac | Family::Breeze | Family::Xp)
            {
                self.c.rect(rect(b.right() - 1., b.y + 3., 1., b.h - 6.), t.line)
            }
            x += w
        }
        if t.family != Family::Win95 {
            let l = if matches!(t.family, Family::Pop | Family::Manga | Family::Contrast) {
                2.
            } else {
                1.
            };
            self.c.rect(rect(r.x, r.bottom() - l, r.w, l), t.line)
        }
    }

    pub fn menu(&mut self, x: f32, y: f32, w: f32, items: &[(&str, &str, &str)], on: usize) -> f32 {
        let t = self.t;
        let (rh, sep, pad) = (
            match t.family {
                Family::Win95 => 20.,
                Family::Xp => 21.,
                Family::Mac => 22.,
                Family::Material => 36.,
                Family::Breeze => 28.,
                _ => 32.,
            },
            9.,
            match t.family {
                Family::Win95 => 3.,
                Family::Xp => 2.,
                Family::Material => 8.,
                Family::Mac => 5.,
                _ => 5.,
            },
        );
        let h = pad * 2. + items.iter().map(|i| if i.0 == "-" { sep } else { rh }).sum::<f32>();
        let r = rect(x, y, w, h);
        self.c.skin(r, &t.menu);
        let e = if t.family == Family::Mac || t.family == Family::Material {
            0.
        } else if matches!(t.family, Family::Win95 | Family::Xp) {
            pad
        } else {
            pad
        };
        let mut y = r.y + pad;
        for (i, (icon, label, key)) in items.iter().enumerate() {
            if *icon == "-" {
                let l = t.menu.border.0.clamp(1., 2.);
                if t.family == Family::Win95 {
                    self.c.rect(rect(x + 4., y + 4., w - 8., 1.), hex(0x808080));
                    self.c.rect(rect(x + 4., y + 5., w - 8., 1.), WHITE)
                } else {
                    self.c.rect(
                        rect(
                            x + if e == 0. { 0. } else { pad + 3. },
                            y + 4.,
                            w - if e == 0. { 0. } else { pad * 2. + 6. },
                            l,
                        ),
                        if t.stroke > 2. { t.text } else { t.line },
                    )
                }
                y += sep;
                continue;
            }
            let b = rect(
                x + e + t.menu.border.0.min(1.),
                y,
                w - (e + t.menu.border.0.min(1.)) * 2.,
                rh,
            );
            let ink = if i == on {
                self.c.skin(b, &t.menu_on);
                t.menu_on.ink
            } else {
                t.menu.ink
            };
            let ix = b.x + if t.family == Family::Material { 16. } else { 8. };
            let mut tx = ix;
            if !icon.is_empty() {
                let s = 16.;
                if crate::icons::APPS.contains(icon) {
                    picture(self.c, t, icon, ix, (b.y + (b.h - s) / 2.).round(), s)
                } else {
                    line_icon(self.c, t, icon, ix, (b.y + (b.h - s) / 2.).round(), s, ink)
                }
                tx += s + if t.family == Family::Material { 20. } else { 9. }
            }
            self.c.label(rect(tx, b.y, b.w, b.h), label, t.body, ink, 0.);
            if !key.is_empty() {
                self.c.label(
                    rect(b.x, b.y, b.w - 10., b.h),
                    key,
                    t.small,
                    if i == on { ink } else { t.dim },
                    1.,
                );
            }
            y += rh
        }
        h
    }

    pub fn tip(&mut self, x: f32, y: f32, s: &str) {
        let t = self.t;
        let f = t.small;
        let w = self.c.measure(s, f) + if t.arrows { 10. } else { 16. };
        let r = rect(x, y, w.ceil(), if t.arrows { 19. } else { 24. });
        self.c.skin(r, &t.tip);
        self.c.label(r, s, f, t.tip.ink, 0.5);
    }

    pub fn rule(&mut self, x: f32, y: f32, w: f32) {
        let t = self.t;
        if t.family == Family::Win95 {
            self.c.rect(rect(x, y, w, 1.), hex(0x808080));
            self.c.rect(rect(x, y + 1., w, 1.), WHITE)
        } else {
            self.c.rect(rect(x, y, w, if t.stroke > 2. { 2. } else { 1. }), t.line)
        }
    }

    pub fn stand(&mut self, x: f32, y: f32, h: f32) {
        let t = self.t;
        if t.family == Family::Win95 {
            self.c.rect(rect(x, y, 1., h), hex(0x808080));
            self.c.rect(rect(x + 1., y, 1., h), WHITE)
        } else {
            self.c.rect(rect(x, y, if t.stroke > 2. { 2. } else { 1. }, h), t.line)
        }
    }

    pub fn key(&mut self, right: f32, r: Rect, s: &str) -> f32 {
        let t = self.t;
        let f = t.small;
        let w = (self.c.measure(s, f) + 10.).ceil();
        let h = if t.arrows { 16. } else { 19. };
        let b = rect(right - w, (r.y + (r.h - h) / 2.).round(), w, h);
        self.c.skin(b, &t.key);
        self.c.label(b, s, f, t.key.ink, 0.5);
        b.x
    }

    /// The strip under a title. Returns the box of its line of tools.
    pub fn toolbar(&mut self, r: Rect) -> (Rect, Rect) {
        let t = self.t;
        let b = rect(r.x, r.y, r.w, t.toolbar_h);
        self.c.skin(b, &t.toolbar);
        if t.family == Family::Win95 {
            self.rule(b.x, b.bottom() - 2., b.w)
        } else {
            let l = if t.stroke > 2. { 2. } else { 1. };
            let col = if t.family == Family::Mac { hex(0xb4b4b4) } else { t.line };
            self.c.rect(rect(b.x, b.bottom() - l, b.w, l), col)
        }
        let p = match t.family {
            Family::Win95 => 2.,
            Family::Xp => 4.,
            Family::Breeze => 6.,
            _ => 10.,
        };
        (rect(b.x + p, b.y, b.w - p * 2., b.h - 1.), rect(r.x, b.bottom(), r.w, r.h - b.h))
    }

    /// The size of a button in a toolbar.
    pub fn tool_size(&self) -> f32 {
        match self.t.family {
            Family::Win95 => 24.,
            Family::Xp => 26.,
            Family::Mac => 24.,
            Family::Breeze => 30.,
            Family::Material => 36.,
            _ => 32.,
        }
    }
}

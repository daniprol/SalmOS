//! Groups, the heads of tables, menus, tips, keys and lines.

use super::sizes::MENU_KEYS_GAP;
use super::*;
use crate::text::Font;

/// An item of a menu.
#[derive(Debug, Clone, Copy, Default)]
pub struct MenuRow<'a> {
    pub icon: Option<&'a str>,
    /// The icon is made of lines, also when there is a picture with colors for it.
    pub is_line: bool,
    /// This item or another one of the menu has an icon, so all labels start further right.
    pub has_icons: bool,
    pub label: &'a str,
    /// The keys that do the same, at the right.
    pub keys: &'a str,
    /// The mouse or the keyboard is on it.
    pub on: bool,
    /// It can't be chosen now.
    pub off: bool,
}

impl Ui<'_> {
    /// A frame with a name.
    pub fn group(&mut self, r: Rect, name: &str) {
        let t = self.theme;
        if name.is_empty() {
            return self.canvas.skin(r, &t.display());
        }
        let above = t.group_above();
        if !t.has_name_on_frame() {
            let font = if t.family == Family::Mac { t.small } else { t.strong };
            let left = if t.family == Family::Mac { 2. } else { 0. };
            self.canvas.label(rect(r.x + left, r.y, r.w, above - 4.), name, font, t.text, 0.);
            return self.canvas.skin(rect(r.x, r.y + above, r.w, r.h - above), &t.group);
        }
        let font = t.name_font();
        let frame = rect(r.x, r.y + above, r.w, r.h - above);
        let w = self.canvas.measure(name, font);
        // The frame stops for the name.
        let (from, to) = (r.x + 9., r.x + 17. + w);
        let parts = [
            rect(r.x - 2., r.y, from - r.x + 2., above * 2.),
            rect(to, r.y, r.right() - to + 6., above * 2.),
            rect(r.x - 2., r.y + above * 2., r.w + 8., r.h),
        ];
        for part in parts {
            self.canvas.clip(part, [0.; 4]);
            if t.family == Family::Win95 {
                let q = rect(frame.x, frame.y, frame.w - 1., frame.h - 1.);
                self.canvas.ring(q.shift(1., 1.), [0.; 4], 1., &WHITE.into());
                self.canvas.ring(q, [0.; 4], 1., &hex(0x808080).into());
            } else {
                self.canvas.skin(frame, &Skin { fill: Fill::None, ..t.group.clone() });
            }
            self.canvas.unclip();
        }
        self.canvas.label(rect(from + 4., r.y, w, above * 2.), name, font, t.group.ink, 0.);
    }

    pub fn head(&mut self, r: Rect, cells: &[(&str, f32, f32)]) {
        let t = self.theme;
        let mut x = r.x;
        let f = match t.family {
            Family::Mac => t.small,
            Family::Shadcn | Family::Material => t.control.track(0.),
            Family::Pop | Family::Manga | Family::Contrast | Family::Breeze => t.strong,
            _ => t.body,
        };
        let f = Font {
            size: if t.family == Family::Shadcn { t.text_size(25.) / 2. } else { f.size },
            ..f
        };
        if t.family != Family::Win95 {
            self.canvas.skin(r, &t.head)
        }
        for (i, (name, w, align)) in cells.iter().enumerate() {
            let b = rect(x, r.y, *w, r.h);
            if t.family == Family::Win95 {
                self.canvas.skin(b, &t.head)
            }
            self.canvas.label_cut(rect(b.x + 8., b.y, b.w - 16., b.h), name, f, t.head.ink, *align);
            if i + 1 < cells.len() && matches!(t.family, Family::Mac | Family::Breeze | Family::Xp)
            {
                let line = self.canvas.hair(1.);
                self.canvas.rect(rect(b.right() - line, b.y + 3., line, b.h - 6.), t.line)
            }
            x += w
        }
        if t.family != Family::Win95 {
            let l = if matches!(t.family, Family::Pop | Family::Manga | Family::Contrast) {
                2.
            } else {
                1.
            };
            let l = self.canvas.hair(l);
            self.canvas.rect(rect(r.x, r.bottom() - l, r.w, l), t.line)
        }
    }

    pub fn menu(&mut self, r: Rect) {
        self.canvas.skin(r, &self.theme.menu);
    }

    /// `r` goes from edge to edge.
    pub fn menu_rule(&mut self, r: Rect) {
        let t = self.theme;
        let y = r.y + 4.;
        if t.family == Family::Win95 {
            return self.rule(r.x + 4., y, r.w - 8.);
        }
        let side = match t.family {
            Family::Mac | Family::Material => 0.,
            _ => t.menu_pad() + 3.,
        };
        let color = if t.is_bold() { t.text } else { t.line };
        let h = t.menu.border.0.clamp(1., 2.);
        self.canvas.rect(rect(r.x + side, y, r.w - side * 2., h), color);
    }

    /// `r` goes from edge to edge.
    pub fn menu_row(&mut self, r: Rect, item: &MenuRow) {
        let t = self.theme;
        let side = match t.family {
            Family::Mac | Family::Material => t.menu.border.0.min(1.),
            _ => t.menu_pad() + t.menu.border.0.min(1.),
        };
        let b = rect(r.x + side, r.y, r.w - side * 2., r.h);
        let look = if item.on { &t.menu_on } else { &t.menu };
        if item.on {
            self.canvas.skin(b, look);
        }
        // Old Windows presses what can't be chosen into the ground.
        let is_pressed_in = item.off && t.family == Family::Win95;
        let ink = if item.off { t.menu_off() } else { look.ink };
        let mut x = b.x + t.menu_inset();
        let size = t.small_icon();
        if let Some(icon) = item.icon {
            let y = (b.y + (b.h - size) / 2.).round();
            if is_picture(icon) && !item.is_line {
                self.small_picture(icon, x, y, size, item.on.then_some(look));
            } else {
                if is_pressed_in {
                    line_icon(self.canvas, t, icon, x + 1., y + 1., size, WHITE);
                }
                line_icon(self.canvas, t, icon, x, y, size, ink);
            }
        }
        if item.has_icons {
            x += t.menu_icon_w();
        }
        let mut right = b.right() - 4.;
        if !item.keys.is_empty() {
            let to = b.right() - t.menu_inset() - 2.;
            let room = rect(b.x, b.y, to - b.x, b.h);
            if is_pressed_in {
                self.canvas.label(room.shift(1., 1.), item.keys, t.small, WHITE, 1.);
            }
            let ink = if item.on || item.off { ink } else { t.dim };
            self.canvas.label(room, item.keys, t.small, ink, 1.);
            right = to - self.canvas.measure(item.keys, t.small) - MENU_KEYS_GAP / 2.;
        }
        let room = rect(x, b.y, right - x, b.h);
        if is_pressed_in {
            self.canvas.label_cut(room.shift(1., 1.), item.label, t.body, WHITE, 0.);
        }
        self.canvas.label_cut(room, item.label, t.body, ink, 0.);
    }

    /// The ground of what went wrong. Returns the color for its text.
    pub fn problem(&mut self, r: Rect) -> Rgba {
        let t = self.theme;
        let (paper, ink) = match t.family {
            Family::Contrast => (BLACK, t.warn),
            _ => (t.warn.mix(WHITE, 0.9), t.warn.mix(BLACK, 0.35)),
        };
        let radius = t.button.normal.radius[0].min(8.);
        self.canvas
            .skin(r, &skin(paper, ink).round(radius).line(t.line_w(), t.warn.mix(paper, 0.4)));
        ink
    }

    pub fn tip(&mut self, r: Rect, text: &str) {
        self.canvas.skin(r, &self.theme.tip);
        self.canvas.label(r, text, self.theme.small, self.theme.tip.ink, 0.5);
    }

    pub fn rule(&mut self, x: f32, y: f32, w: f32) {
        let t = self.theme;
        if t.family == Family::Win95 {
            self.canvas.rect(rect(x, y, w, 1.), hex(0x808080));
            self.canvas.rect(rect(x, y + 1., w, 1.), WHITE)
        } else {
            let line = self.canvas.hair(if t.stroke > 2. { 2. } else { 1. });
            self.canvas.rect(rect(x, y, w, line), t.line)
        }
    }

    pub fn stand(&mut self, x: f32, y: f32, h: f32) {
        let t = self.theme;
        if t.family == Family::Win95 {
            self.canvas.rect(rect(x, y, 1., h), hex(0x808080));
            self.canvas.rect(rect(x + 1., y, 1., h), WHITE)
        } else {
            let line = self.canvas.hair(if t.stroke > 2. { 2. } else { 1. });
            self.canvas.rect(rect(x, y, line, h), t.line)
        }
    }

    /// The name of a key, such as `Enter`.
    pub fn key(&mut self, r: Rect, name: &str) {
        self.canvas.skin(r, &self.theme.key);
        self.canvas.label(r, name, self.theme.small, self.theme.key.ink, 0.5);
    }
}

impl Theme {
    /// The color of an item that can't be chosen now.
    pub(super) fn menu_off(&self) -> Rgba {
        let ground = if let Fill::Solid(color) = self.menu.fill { color } else { WHITE };
        match self.family {
            Family::Win95 => hex(0x808080),
            _ => self.menu.ink.mix(ground, 0.6),
        }
    }

    /// The name of a group is on its frame. In the other themes it is above it.
    fn has_name_on_frame(&self) -> bool {
        self.is_classic() || self.family == Family::Manga
    }

    fn name_font(&self) -> Font {
        if self.family == Family::Manga { self.strong } else { self.body }
    }

    /// From the top of a group to its frame.
    fn group_above(&self) -> f32 {
        if self.has_name_on_frame() {
            (self.name_font().size * 0.6).round()
        } else {
            self.tall(if self.family == Family::Mac { 18. } else { 26. })
        }
    }

    /// The box of a group without a name, such as the display of a calculator.
    fn display(&self) -> Skin {
        match self.family {
            Family::Shadcn => self.tab_strip.clone().round(8.),
            _ => self.field.normal.clone(),
        }
    }

    /// The room inside of a group.
    pub fn group_inside(&self, r: Rect, name: &str) -> Rect {
        if name.is_empty() {
            return rect(r.x + 12., r.y + 8., r.w - 24., r.h - 16.);
        }
        let above = self.group_above();
        let inside = rect(r.x, r.y + above, r.w, r.h - above).inset(self.pad);
        if self.has_name_on_frame() {
            rect(inside.x, inside.y + 4., inside.w, inside.h - 4.)
        } else {
            inside
        }
    }
}

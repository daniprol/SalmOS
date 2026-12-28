//! The icons on the desktop.

use super::*;
use crate::text::{Font, measure};
use crate::wall::wall;

/// The height of the name of an icon.
const NAME_H: f32 = 17.;

impl Theme {
    /// The room for an icon with its name.
    pub fn desk_icon_size(&self) -> (f32, f32) {
        let more = self.desk_picture() - self.usual_desk_picture();
        ((84. + more).max(self.text_size(84.)), 76. + more + self.desk_name_h() - NAME_H)
    }

    fn desk_name_h(&self) -> f32 {
        let line = self.desk_font().size - self.desk_font().size / self.sizes.text;
        NAME_H + (line * 1.3).round()
    }

    fn desk_font(&self) -> Font {
        match self.family {
            Family::Win95 | Family::Xp => self.body,
            Family::Upstream
            | Family::Shadcn
            | Family::Breeze
            | Family::Xfce
            | Family::Material => self.small.size(self.text_size(12.)),
            _ => self.small,
        }
    }

    /// Behind the name of a chosen icon.
    fn desk_chosen(&self) -> Skin {
        match self.family {
            // The color of a chosen row can hardly be seen on the wallpaper there.
            Family::Upstream | Family::Shadcn | Family::Pop => skin(self.text, WHITE).round(5.),
            _ => self.select.clone().flat(),
        }
    }

    fn usual_desk_picture(&self) -> f32 {
        if self.family == Family::Win95 { 32. } else { 44. }
    }

    fn desk_picture(&self) -> f32 {
        (self.usual_desk_picture() * self.sizes.desktop_icons).round()
    }
}

impl Ui<'_> {
    pub fn wallpaper(&mut self) {
        wall(self.canvas, self.theme.wall);
    }

    /// `chosen` icons open with the next key or click. In a window there is no wallpaper behind the
    /// name.
    pub fn desk_icon(&mut self, r: Rect, icon: &str, name: &str, chosen: bool, in_window: bool) {
        let t = self.theme;
        let (size, font) = (t.desk_picture(), t.desk_font());
        picture(self.canvas, t, icon, (r.x + (r.w - size) / 2.).round(), r.y, size);
        // The ground of a chosen name goes a little further, but not into the next icon.
        let w = measure(name, font).min(r.w - 14.);
        let label = rect((r.x + (r.w - w) / 2.).round(), r.y + size + 6., w, t.desk_name_h());
        let around = rect(label.x - 6., label.y, label.w + 12., label.h);
        if chosen {
            let look = t.desk_chosen();
            self.canvas.skin(around, &look);
            return self.canvas.label_cut(label, name, font, look.ink, 0.);
        }
        if in_window {
            return self.canvas.label_cut(label, name, font, t.text, 0.);
        }
        if matches!(t.family, Family::Pop | Family::Manga) {
            let radius = if t.family == Family::Pop { 5. } else { 0. };
            self.canvas.skin(around, &skin(WHITE, t.text).round(radius).line(1.5, t.text));
        }
        if t.family == Family::Upstream {
            // The lines of the water would go through the letters.
            self.canvas.skin(around, &skin(WHITE.alpha(72), t.text).round(7.));
        }
        if t.desk_shadow.3 > 0 {
            self.canvas.label_cut(label.shift(0., 1.), name, font, t.desk_shadow, 0.);
            self.canvas.label_cut(label.shift(1., 1.), name, font, t.desk_shadow.alpha(40), 0.);
        }
        self.canvas.label_cut(label, name, font, t.desk_text, 0.);
    }
}

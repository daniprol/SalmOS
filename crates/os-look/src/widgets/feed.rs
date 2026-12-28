//! The rows of a feed, such as the letters in a mailbox: how high they are, the signs at their start,
//! the suggestion at their end, and the bars where a row is still missing.

use super::*;
use crate::text::{Face, Font, measure};

/// Between the icon and the label of a suggestion, and between them and its edge.
const HINT_GAP: f32 = 4.;
const HINT_PAD: f32 = 7.;

impl Theme {
    /// The width and height of the small icons in a row.
    pub fn feed_icon(&self) -> f32 {
        self.icon_size(14.)
    }

    /// And of the one in a suggestion.
    fn hint_icon(&self) -> f32 {
        self.icon_size(12.)
    }

    /// The height of a row with one line of text, or with two.
    pub fn feed_row_h(&self, is_wide: bool) -> f32 {
        let space = match self.family {
            Family::Win95 => 6.,
            Family::Xp => 8.,
            Family::Contrast => 12.,
            _ => 16.,
        };
        let space = self.space(space);
        if is_wide { self.line_h + space } else { self.line_h * 2. + space + 2. }
    }

    /// The letters of a row. What was read already is lighter, also in a theme that writes everything
    /// in bold letters.
    pub fn feed_font(&self, is_strong: bool) -> Font {
        if is_strong {
            return self.strong;
        }
        let is_bold = self.body.face == self.strong.face;
        let face = match self.body.face {
            Face::InterMedium if self.family == Family::Contrast => Face::Inter,
            Face::ComicBold if is_bold => Face::Comic,
            Face::InterSemi if is_bold => Face::Inter,
            Face::GeistSemi if is_bold => Face::Geist,
            face => face,
        };
        Font { face, ..self.body }
    }

    /// The space around the sign at the start of a row, on each side.
    pub fn feed_pad(&self) -> f32 {
        if self.is_classic() { 6. } else { 9. }
    }

    pub fn feed_hint_w(&self, label: &str) -> f32 {
        HINT_PAD * 2. + self.hint_icon() + HINT_GAP + measure(label, self.small).ceil()
    }

    pub fn feed_hint_h(&self) -> f32 {
        if self.is_classic() { self.line_h } else { self.tall(21.) }
    }
}

impl Ui<'_> {
    /// The color for the less important words of a row. It can be read on the ground of the row.
    pub fn feed_quiet(&self, ink: Rgba, on: bool, hover: bool) -> Rgba {
        let t = self.theme;
        let ground = match () {
            _ if on && self.front => &t.select.fill,
            _ if on => &t.select_off.fill,
            _ if hover && t.hover.fill != Fill::None => &t.hover.fill,
            _ => &t.view,
        };
        let ground = bar::behind(ground);
        let softer = ink.mix(ground, 0.22);
        let can_be_read = |color: &Rgba| readable::contrast(*color, ground) >= 4.6;
        // Its quiet texts are as white as the others, and nothing would tell the two apart.
        let first = if t.family == Family::Contrast { softer } else { t.dim };
        [first, softer].into_iter().find(can_be_read).unwrap_or(ink)
    }

    /// Between two rows. Windows 95 has nothing there.
    pub fn feed_line(&mut self, x: f32, y: f32, w: f32) {
        let t = self.theme;
        let color = match t.family {
            Family::Win95 => return,
            Family::Xp => hex(0xe6e2d0),
            Family::Contrast => t.line.alpha(45),
            Family::Pop | Family::Manga => t.line.alpha(18),
            _ => t.line,
        };
        self.canvas.rect(rect(x, y, w, self.canvas.hair(1.)), color);
    }

    /// The sign of something new, in the middle of `r`.
    pub fn feed_dot(&mut self, r: Rect, ink: Rgba) {
        let radius = if self.theme.is_bold() { 4.5 } else { 3.75 };
        self.dot(r.x + r.w / 2., r.y + r.h / 2., radius, &ink.into());
    }

    /// The box for marking a row.
    pub fn feed_check(&mut self, r: Rect, is_marked: bool, is_hovered: bool) {
        let state = match () {
            _ if is_marked => State::On,
            _ if is_hovered => State::Hover,
            _ => State::Normal,
        };
        let look = self.theme.check_box.get(state).clone();
        self.canvas.skin(r, &look);
        if is_marked {
            self.tick(r, look.ink);
        }
        if is_hovered && !is_marked {
            self.tick(r, self.theme.dim.alpha(60));
        }
    }

    pub fn feed_icon(&mut self, name: &str, x: f32, y: f32, ink: Rgba) {
        line_icon(self.canvas, self.theme, name, x, y, self.theme.feed_icon(), ink);
    }

    /// What the agent suggests for a row. It is dotted, like every suggestion.
    pub fn feed_hint(&mut self, r: Rect, label: &str, is_hovered: bool) {
        let t = self.theme;
        let radius = t.ghost.radius[0].min(r.h / 2.);
        let (ground, ink) = if is_hovered {
            (Fill::Solid(t.agent), t.on_agent)
        } else {
            (t.ghost.fill.clone(), t.agent)
        };
        self.canvas.skin(r, &skin(ground, ink).round(radius));
        self.canvas.dashed(
            r,
            radius,
            1.,
            [3., 2.],
            if t.is_bold() { t.agent } else { t.agent.alpha(65) },
        );
        let icon = t.hint_icon();
        let y = (r.y + (r.h - icon) / 2.).round();
        line_icon(self.canvas, t, "sparkles", r.x + HINT_PAD, y, icon, ink);
        let x = r.x + HINT_PAD + icon + HINT_GAP;
        let room = rect(x, r.y, r.right() - HINT_PAD - x, r.h);
        self.canvas.label_cut(room, label, t.small, ink, 0.);
    }

    /// Stands for a text that is not here yet.
    pub fn feed_bar(&mut self, r: Rect) {
        let t = self.theme;
        let round = if t.is_classic() { 0. } else { (r.h / 2.).min(4.) };
        let ink = t.text.alpha(if t.family == Family::Contrast { 35 } else { 9 });
        self.canvas.skin(r, &skin(ink, ink).round(round));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_row_can_be_read_on_every_ground() {
        for theme in crate::theme::all() {
            let mut canvas = Canvas::new(1., 1., 1.);
            for front in [true, false] {
                let ui = Ui { canvas: &mut canvas, theme: &theme, front };
                let look = if front { &theme.select } else { &theme.select_off };
                for (ground, ink, on) in [(look, look.ink, true), (&theme.hover, theme.text, false)]
                {
                    if ground.fill == Fill::None {
                        continue;
                    }
                    let quiet = ui.feed_quiet(ink, on, true);
                    let contrast = readable::contrast(quiet, bar::behind(&ground.fill));
                    assert!(contrast >= 4.5, "{} {contrast}", theme.id);
                }
            }
        }
    }

    #[test]
    fn what_is_new_has_other_letters_in_every_theme() {
        for theme in crate::theme::all() {
            assert_ne!(theme.feed_font(true), theme.feed_font(false), "{}", theme.id);
        }
    }
}

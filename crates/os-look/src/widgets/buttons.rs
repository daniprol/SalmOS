//! Buttons, with words, with an icon, or both.

use super::*;
use crate::canvas::*;
use crate::skin::*;
use crate::text::Face;
use crate::theme::*;

impl Theme {
    /// The button for what people most likely want. When it is off, it looks like any other one
    /// that is off, unless the theme has a look for that.
    fn main_button(&self, state: State) -> &Skin {
        let has_look = state != State::Off || self.primary.off.is_some();
        if has_look { self.primary.get(state) } else { self.button.get(state) }
    }
}

impl Ui<'_> {
    pub fn button(&mut self, r: Rect, label: &str, icon: Option<&str>, kind: Kind, state: State) {
        let t = self.theme;
        let label = &t.caps(label);
        let normal = t.button.get(state);
        let mut s = match (kind, &t.second) {
            (Kind::Primary, _) => t.main_button(state).clone(),
            (Kind::Ghost, _) => t.ghost.clone().ink(t.agent),
            (Kind::Fix, _) => t.fix.clone(),
            (Kind::Plain, _) => self.plain(state),
            (Kind::Accent, Some(second)) if state == State::Normal => second.clone(),
            (Kind::Accent, None) if state != State::Down => normal.clone().ink(t.link),
            _ => normal.clone(),
        };
        if state == State::Off && matches!(kind, Kind::Accent | Kind::Plain) {
            s.ink = t.button.get(State::Off).ink;
        }
        // Boxes with a hard shadow move onto it when they are pressed.
        let push = match (state, t.family) {
            (State::Down, Family::Pop) => 2.5,
            (State::Down, Family::Win95) => 1.,
            _ => 0.,
        };
        let r = if t.family == Family::Pop { r.shift(push, push) } else { r };
        self.canvas.skin(r, &s);
        if kind == Kind::Ghost {
            self.canvas.dashed(r, s.radius[0].min(r.h / 2.), 1.5, [4., 3.], t.agent);
        }
        let r = if t.family == Family::Win95 { r.shift(push, push) } else { r };
        if state == State::Off && t.family == Family::Win95 {
            self.words(r.shift(1., 1.), label, icon, WHITE);
        }
        self.words(r, label, icon, s.ink);
    }

    /// Only words, until the mouse is on them.
    fn plain(&self, state: State) -> Skin {
        let ground = match state {
            State::Normal | State::Off => Skin::default(),
            // Some themes have a strong color below what is switched on, and a link is not readable there.
            State::On => return self.theme.tool.get(state).clone(),
            _ if self.is(Family::Win95) => Skin::default(),
            _ => self.theme.tool.get(state).clone(),
        };
        ground.ink(self.theme.link)
    }

    /// A key of the calculator: a button with a larger sign on it.
    pub fn key_cap(&mut self, r: Rect, sign: &str, kind: Kind, state: State) {
        let mut t = self.theme.clone();
        t.control.size = if t.family == Family::Win95 {
            t.text_size(11.)
        } else {
            t.control.size
                + if sign.chars().all(|c| c.is_ascii_digit() || "().C".contains(c)) {
                    2.
                } else {
                    6.
                }
        };
        if t.family == Family::Win95 {
            t.control.face = Face::PixelBold
        }
        Ui { canvas: &mut *self.canvas, theme: &t, front: self.front }
            .button(r, sign, None, kind, state);
    }

    pub(super) fn words(&mut self, r: Rect, label: &str, icon: Option<&str>, ink: Rgba) {
        let f = self.theme.control;
        let w = self.canvas.measure(label, f);
        let i = icon.map_or(0., |_| self.theme.icon + if label.is_empty() { 0. } else { 6. });
        let x = (r.x + (r.w - w - i) / 2.).round();
        if let Some(n) = icon {
            line_icon(
                self.canvas,
                self.theme,
                n,
                x,
                (r.y + (r.h - self.theme.icon) / 2.).round(),
                self.theme.icon,
                ink,
            )
        }
        let x = x.max(r.x + 3.);
        self.canvas.label_cut(rect(x + i, r.y, w.min(r.right() - x - i), r.h), label, f, ink, 0.);
    }

    /// An icon in a toolbar.
    pub fn tool(&mut self, r: Rect, icon: &str, state: State) {
        let s = self.theme.tool.get(state).clone();
        self.canvas.skin(r, &s);
        if state == State::Off && self.is(Family::Win95) {
            self.icon(icon, r.shift(1., 1.), WHITE)
        }
        self.icon(icon, r, s.ink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_main_button_that_is_off_looks_different_in_every_theme() {
        for theme in crate::theme::all() {
            let (on, off) = (theme.main_button(State::Normal), theme.main_button(State::Off));
            assert_ne!(on, off, "{}", theme.id);
        }
    }
}

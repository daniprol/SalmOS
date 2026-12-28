//! The number of new things that wait, such as `12`.

use super::*;
use crate::text::{Font, measure};
use crate::theme::readable::contrast;

/// A larger number says nothing more, and needs more room.
const MOST: usize = 99;

impl Theme {
    fn badge_h(&self) -> f32 {
        self.text_size(16.)
    }

    fn badge_font(&self) -> Font {
        self.small.size(self.text_size(11.))
    }
}

/// The text of a badge, and its width.
fn words(t: &Theme, count: usize) -> (String, f32) {
    let text = if count > MOST { format!("{MOST}+") } else { count.to_string() };
    let w = measure(&text, t.badge_font()).ceil() + 8.;
    (text, w.max(t.badge_h()))
}

pub fn badge_w(t: &Theme, count: usize) -> f32 {
    words(t, count).1
}

impl Ui<'_> {
    /// Its right end is at `right`, and its middle at `y`.
    pub fn badge(&mut self, right: f32, y: f32, count: usize) {
        let t = self.theme;
        let (text, w) = words(t, count);
        let h = t.badge_h();
        let r = rect((right - w).round(), (y - h / 2.).round(), w, h);
        let ink = if contrast(t.accent, WHITE) >= 3. { WHITE } else { BLACK };
        let round = if t.is_classic() { 0. } else { h / 2. };
        self.canvas.skin(r, &skin(t.accent, ink).round(round));
        self.canvas.label(r, &text, t.badge_font(), ink, 0.5);
    }
}

//! The number of new things that wait, such as `12`.

use super::*;
use crate::text::measure;
use crate::theme::readable::contrast;

const BADGE_H: f32 = 16.;
const LETTERS: f32 = 11.;
/// A larger number says nothing more, and needs more room.
const MOST: usize = 99;

/// The text of a badge, and its width.
fn words(t: &Theme, count: usize) -> (String, f32) {
    let text = if count > MOST { format!("{MOST}+") } else { count.to_string() };
    let w = measure(&text, t.small.size(LETTERS)).ceil() + 8.;
    (text, w.max(BADGE_H))
}

pub fn badge_w(t: &Theme, count: usize) -> f32 {
    words(t, count).1
}

impl Ui<'_> {
    /// Its right end is at `right`, and its middle at `y`.
    pub fn badge(&mut self, right: f32, y: f32, count: usize) {
        let t = self.t;
        let (text, w) = words(t, count);
        let r = rect((right - w).round(), (y - BADGE_H / 2.).round(), w, BADGE_H);
        let ink = if contrast(t.accent, WHITE) >= 3. { WHITE } else { BLACK };
        let round = if t.is_classic() { 0. } else { BADGE_H / 2. };
        self.c.skin(r, &skin(t.accent, ink).round(round));
        self.c.label(r, &text, t.small.size(LETTERS), ink, 0.5);
    }
}

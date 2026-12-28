//! Rows that the mouse carries, and the row that would take them.

use super::badge::badge_w;
use super::*;
use crate::text::{measure, shorten};

/// Beside the label.
const CARGO_PAD: f32 = 10.;
/// A longer label is cut.
const MOST_LABEL: f32 = 180.;

/// The label beside the mouse, with the number of rows when there are several.
pub fn cargo_size(t: &Theme, label: &str, count: usize) -> (f32, f32) {
    let number = if count > 1 { badge_w(t, count) + 6. } else { 0. };
    let label = measure(&shorten(label, t.body, MOST_LABEL), t.body).min(MOST_LABEL).ceil();
    (label + number + CARGO_PAD * 2., t.tall(26.))
}

impl Ui<'_> {
    pub fn cargo(&mut self, r: Rect, label: &str, count: usize) {
        let t = self.theme;
        self.canvas.skin(r, &t.menu);
        let mut room = rect(r.x + CARGO_PAD, r.y, r.w - CARGO_PAD * 2., r.h);
        if count > 1 {
            self.badge(room.right(), r.y + r.h / 2., count);
            room.w -= badge_w(t, count) + 6.;
        }
        let label = shorten(label, t.body, MOST_LABEL);
        self.canvas.label(room, &label, t.body, t.menu.ink, 0.);
    }

    /// The row onto which something would be dropped now.
    pub fn drop_row(&mut self, r: Rect) {
        let t = self.theme;
        let radius = t.select.radius[0];
        self.canvas.skin(r, &skin(t.accent.alpha(12), t.text).round(radius));
        self.canvas.ring(r.inset(1.), [(radius - 1.).max(0.); 4], 2., &Fill::Solid(t.accent));
    }
}

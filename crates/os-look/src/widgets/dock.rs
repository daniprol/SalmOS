//! The dock: pictures of the apps at the bottom of the screen, for themes that have one.

use super::*;

/// The size of the pictures in the dock, and the space between them.
const DOCK_ICON: f32 = 50.;
const DOCK_GAP: f32 = 8.;
pub(super) const DOCK_H: f32 = 64.;
/// From the bottom of the screen to the dock.
pub(super) const DOCK_BELOW: f32 = 6.;

/// The dock for this many pictures.
pub fn dock_box(w: f32, h: f32, count: usize) -> Rect {
    let count = count.max(1) as f32;
    let dock_w = count * DOCK_ICON + (count - 1.) * DOCK_GAP + 20.;
    rect(((w - dock_w) / 2.).round(), h - DOCK_BELOW - DOCK_H, dock_w, DOCK_H)
}

/// The place of a picture in the dock.
pub fn dock_item(dock: Rect, index: usize) -> Rect {
    let x = dock.x + 10. + index as f32 * (DOCK_ICON + DOCK_GAP);
    rect(x, dock.y, DOCK_ICON, dock.h)
}

impl Ui<'_> {
    pub fn dock(&mut self, r: Rect) {
        self.c.skin(r, &self.t.tray);
    }

    /// A picture in the dock. A dot says that the app runs.
    pub fn dock_icon(&mut self, r: Rect, task: Task, runs: bool, state: State) {
        let y = r.y + if state == State::Hover { 1. } else { 5. };
        if state == State::Down {
            self.c.fade(0.7);
        }
        picture(self.c, self.t, task.icon, r.x, y, r.w);
        if state == State::Down {
            self.c.unfade();
        }
        if task.news {
            self.news(rect(r.x, y, r.w, r.w));
        }
        if task.waiting > 0 {
            self.badge(r.right() + 4., y + 5., task.waiting);
        }
        if runs {
            let dot = rect(r.x + r.w / 2. - 2., r.bottom() - 7., 4., 4.);
            self.c.skin(dot, &skin(hex(0x1f2430), BLACK).round(2.));
        }
    }
}

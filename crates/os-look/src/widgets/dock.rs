//! The dock: pictures of the apps at the bottom of the screen, for themes that have one.

use super::*;

/// The size of the pictures in the dock, and the space between them.
const DOCK_ICON: f32 = 50.;
const DOCK_GAP: f32 = 8.;
pub(super) const DOCK_H: f32 = 64.;
/// From the bottom of the screen to the dock.
pub(super) const DOCK_BELOW: f32 = 6.;

/// The space at both ends of the dock.
const DOCK_END: f32 = 10.;

/// The dock for this many pictures, and the place of each. When there are too many, they get smaller.
pub fn dock_boxes(w: f32, h: f32, count: usize) -> (Rect, Vec<Rect>) {
    let many = count.max(1) as f32;
    let room = w - (DOCK_BELOW + DOCK_END) * 2.;
    let share = (room / (many * (DOCK_ICON + DOCK_GAP) - DOCK_GAP)).min(1.);
    let (size, step) = ((DOCK_ICON * share).floor(), (DOCK_ICON + DOCK_GAP) * share);
    let dock_w = (step * (many - 1.) + size + DOCK_END * 2.).ceil();
    let dock = rect(((w - dock_w) / 2.).round(), h - DOCK_BELOW - DOCK_H, dock_w, DOCK_H);
    let item = |index: usize| {
        rect((dock.x + DOCK_END + index as f32 * step).round(), dock.y, size, DOCK_H)
    };
    (dock, (0..count).map(item).collect())
}

impl Ui<'_> {
    pub fn dock(&mut self, r: Rect) {
        self.c.skin(r, &self.t.tray);
    }

    /// Behind the picture that the keyboard is on. It goes before the picture.
    pub fn dock_chosen(&mut self, r: Rect) {
        let ground = rect(r.x - 4., r.y + 2., r.w + 8., r.h - 4.);
        self.c.skin(ground, &skin(BLACK.a(45), WHITE).round(12.));
    }

    /// A picture in the dock. A dot says that the app runs.
    pub fn dock_icon(&mut self, r: Rect, task: Task, runs: bool, state: State) {
        let above = ((DOCK_ICON - r.w) / 2.).round();
        let y = r.y + above + if state == State::Hover { 1. } else { 5. };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_pictures_still_fit_on_the_screen() {
        for count in [0, 1, 12, 40] {
            let (dock, items) = dock_boxes(1024., 640., count);
            assert!(dock.x >= 0. && dock.right() <= 1024.);
            assert!(items.iter().all(|item| item.x >= dock.x && item.right() <= dock.right()));
            assert!(items.windows(2).all(|two| two[0].right() <= two[1].x));
        }
        assert_eq!(dock_boxes(1024., 640., 3).1[1].w, DOCK_ICON);
    }
}

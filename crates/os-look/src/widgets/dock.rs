//! The dock: pictures of the apps at the bottom of the screen, for themes that have one.

use super::*;

/// The usual size of the pictures in the dock, and the space between them.
const DOCK_ICON: f32 = 50.;
const DOCK_GAP: f32 = 8.;
/// Above and below the pictures, with the dot of an app that runs.
const DOCK_AROUND: f32 = 14.;
/// From the bottom of the screen to the dock.
pub(super) const DOCK_BELOW: f32 = 6.;

/// The space at both ends of the dock.
const DOCK_END: f32 = 10.;

impl Theme {
    fn dock_icon(&self) -> f32 {
        (DOCK_ICON * self.sizes.desktop_icons).round()
    }

    pub(super) fn dock_h(&self) -> f32 {
        self.dock_icon() + DOCK_AROUND
    }
}

/// The dock for this many pictures, and the place of each. When there are too many, they get smaller.
pub fn dock_boxes(t: &Theme, w: f32, h: f32, count: usize) -> (Rect, Vec<Rect>) {
    let (icon, dock_h) = (t.dock_icon(), t.dock_h());
    let many = count.max(1) as f32;
    let room = w - (DOCK_BELOW + DOCK_END) * 2.;
    let share = (room / (many * (icon + DOCK_GAP) - DOCK_GAP)).min(1.);
    let (size, step) = ((icon * share).floor(), (icon + DOCK_GAP) * share);
    let dock_w = (step * (many - 1.) + size + DOCK_END * 2.).ceil();
    let dock = rect(((w - dock_w) / 2.).round(), h - DOCK_BELOW - dock_h, dock_w, dock_h);
    let item = |index: usize| {
        rect((dock.x + DOCK_END + index as f32 * step).round(), dock.y, size, dock_h)
    };
    (dock, (0..count).map(item).collect())
}

impl Ui<'_> {
    pub fn dock(&mut self, r: Rect) {
        self.canvas.skin(r, &self.theme.tray);
    }

    /// Behind the picture that the keyboard is on. It goes before the picture.
    pub fn dock_chosen(&mut self, r: Rect) {
        let ground = rect(r.x - 4., r.y + 2., r.w + 8., r.h - 4.);
        self.canvas.skin(ground, &skin(BLACK.alpha(45), WHITE).round(12.));
    }

    /// A picture in the dock. A dot says that the app runs.
    pub fn dock_icon(&mut self, r: Rect, task: Task, runs: bool, state: State) {
        let above = ((self.theme.dock_icon() - r.w) / 2.).round();
        let y = r.y + above + if state == State::Hover { 1. } else { 5. };
        if state == State::Down {
            self.canvas.fade(0.7);
        }
        picture(self.canvas, self.theme, task.icon, r.x, y, r.w);
        if state == State::Down {
            self.canvas.unfade();
        }
        if task.news {
            self.news(rect(r.x, y, r.w, r.w));
        }
        if task.waiting > 0 {
            self.badge(r.right() + 4., y + 5., task.waiting);
        }
        if runs {
            let dot = rect(r.x + r.w / 2. - 2., r.bottom() - 7., 4., 4.);
            self.canvas.skin(dot, &skin(hex(0x1f2430), BLACK).round(2.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_pictures_still_fit_on_the_screen() {
        let theme = &all()[1];
        for count in [0, 1, 12, 40] {
            let (dock, items) = dock_boxes(theme, 1024., 640., count);
            assert!(dock.x >= 0. && dock.right() <= 1024.);
            assert!(items.iter().all(|item| item.x >= dock.x && item.right() <= dock.right()));
            assert!(items.windows(2).all(|two| two[0].right() <= two[1].x));
        }
        assert_eq!(dock_boxes(theme, 1024., 640., 3).1[1].w, DOCK_ICON);
    }
}

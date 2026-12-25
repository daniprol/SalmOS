//! The bar of the desktop, and the dock that some themes have.

use super::sizes::SMALL_ICON;
use super::*;
use crate::icons::mark;
use crate::text::{Font, measure};

/// The size of the pictures in the dock, and the space between them.
pub const DOCK_ICON: f32 = 50.;
pub const DOCK_GAP: f32 = 8.;
const DOCK_H: f32 = 64.;
/// From the bottom of the screen to the dock.
const DOCK_BELOW: f32 = 6.;

/// Where the bar is on a screen, and what it leaves for windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarBoxes {
    pub bar: Rect,
    /// The part of the bar where its buttons are.
    pub inner: Rect,
    pub work: Rect,
}

pub fn bar_boxes(t: &Theme, w: f32, h: f32) -> BarBoxes {
    let bar = match t.bar_style {
        Bar::Top | Bar::Dock => rect(0., 0., w, t.bar_h),
        Bar::Floating => rect(8., h - t.bar_h - 8., w - 16., t.bar_h),
        Bar::Full => rect(0., h - t.bar_h, w, t.bar_h),
    };
    let work = match t.bar_style {
        Bar::Top => rect(0., bar.bottom(), w, h - bar.h),
        Bar::Dock => rect(0., bar.bottom(), w, h - bar.h - DOCK_H - DOCK_BELOW * 2.),
        Bar::Floating => rect(0., 0., w, bar.y - 4.),
        Bar::Full => rect(0., 0., w, bar.y),
    };
    let (x, y) = match t.family {
        Family::Xp => (0., 0.),
        Family::Win95 => (2., 4.),
        Family::Xfce => (3., 3.),
        Family::Mac => (12., 2.),
        Family::Breeze => (6., 6.),
        _ => (8., 8.),
    };
    let (below, end) = match t.family {
        Family::Win95 => (2., 2.),
        Family::Xp => (0., 0.),
        _ => (y, x),
    };
    let inner = rect(bar.x + x, bar.y + y, bar.w - x - end, bar.h - y - below);
    BarBoxes { bar, inner, work }
}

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

/// A window on the bar.
#[derive(Debug, Clone, Copy)]
pub struct Task<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    /// The window is in front.
    pub front: bool,
    /// The window is not on the screen.
    pub away: bool,
}

impl Theme {
    fn start_font(&self) -> Font {
        if self.family == Family::Xp { self.title.size(17.) } else { self.strong }
    }

    fn start_logo(&self) -> f32 {
        match self.family {
            Family::Win95 => 16.,
            Family::Xfce => 18.,
            Family::Mac => 20.,
            _ => 22.,
        }
    }

    /// The space before the picture of the start button, and all the space around its parts.
    fn start_space(&self) -> (f32, f32) {
        match self.family {
            Family::Win95 => (4., 13.),
            Family::Xp => (10., 32.),
            Family::Xfce => (6., 20.),
            Family::Mac => (3., 6.),
            _ => (9., 26.),
        }
    }

    pub fn start_w(&self, label: &str) -> f32 {
        let word = if self.family == Family::Mac { 0. } else { measure(label, self.start_font()) };
        (self.start_logo() + word + self.start_space().1).ceil()
    }

    /// Between the start button and the first window.
    pub fn start_gap(&self) -> f32 {
        match self.family {
            Family::Win95 => 5.,
            Family::Xp => 8.,
            _ => 10.,
        }
    }

    /// The width of a window on the bar when there is enough room.
    pub fn task_w(&self, title: &str) -> f32 {
        if self.is_classic() {
            return 150.;
        }
        (measure(title, self.body) + 46.).ceil().clamp(108., 200.)
    }

    pub fn task_gap(&self) -> f32 {
        if self.is_classic() { 3. } else { 4. }
    }

    /// The part of the bar that is a window button, from top to bottom.
    pub fn task_box(&self, inner: Rect) -> Rect {
        if self.family == Family::Xp {
            rect(inner.x, inner.y + 4., inner.w, inner.h - 7.)
        } else {
            inner
        }
    }

    pub fn ask_h(&self, inner: Rect) -> f32 {
        match self.family {
            Family::Xp => 24.,
            Family::Win95 => inner.h,
            _ => inner.h.min(34.),
        }
    }

    pub fn ask_w(&self, label: &str, key: &str) -> f32 {
        let key_w = if key.is_empty() { 0. } else { measure(key, self.small) + 8. };
        (measure(label, self.strong) + key_w + 46.).ceil()
    }

    fn clock_font(&self) -> Font {
        match self.family {
            Family::Shadcn | Family::Material | Family::Breeze | Family::Xfce => self.control,
            _ => self.body,
        }
    }

    pub fn clock_w(&self, clock: &str) -> f32 {
        let around = match self.family {
            Family::Win95 => 18.,
            Family::Xp => 30.,
            _ => 16.,
        };
        (measure(clock, self.clock_font()) + around).ceil()
    }

    /// Undo and redo, and what else is on the bar.
    pub fn bar_tool(&self, inner: Rect) -> f32 {
        if self.family == Family::Mac { 24. } else { inner.h.min(32.) }
    }
}

impl Ui<'_> {
    pub fn bar(&mut self, r: Rect) {
        let t = self.t;
        self.c.skin(r, &t.bar);
        match t.family {
            Family::Pop | Family::Manga | Family::Contrast => {
                self.c.rect(rect(r.x, r.y - 1., r.w, 2.5), t.text);
            }
            Family::Shadcn => self.c.rect(rect(r.x, r.y, r.w, 1.), t.line),
            _ => {}
        }
    }

    pub fn start(&mut self, r: Rect, label: &str, state: State) {
        let t = self.t;
        let s = t.start.get(state).clone();
        self.c.skin(r, &s);
        let (font, logo) = (t.start_font(), t.start_logo());
        let push = if t.family == Family::Win95 && state == State::On { 1. } else { 0. };
        let x = r.x + t.start_space().0 + push;
        let y = (r.y + (r.h - logo) / 2.).round() + push;
        match t.family {
            Family::Manga => mark(self.c, x, y, logo, s.ink, t.text),
            Family::Mac => return mark(self.c, x, y, logo, t.text, hex(0xe8e8ee)),
            _ => self.small_picture("salmon", x, y, logo, (state == State::On).then_some(&s)),
        }
        let gap = if t.family == Family::Win95 { 3. } else { 6. };
        let word = rect(x + logo + gap, r.y + push, r.right() - x - logo - gap, r.h);
        if word.w < measure(label, font) - 1. {
            return;
        }
        if t.family == Family::Xp {
            self.c.label(word.shift(1., 1.), label, font, BLACK.a(45), 0.);
        }
        self.c.label(word, label, font, s.ink, 0.);
    }

    /// `r` is the button, `bar` the whole bar.
    pub fn task(&mut self, r: Rect, bar: Rect, task: Task, state: State) {
        let t = self.t;
        let mut s = t.task.get(state).clone();
        if task.away {
            s.ink = s.ink.mix(behind(&t.bar.fill), 0.3);
        }
        self.c.skin(r, &s);
        let push = if t.family == Family::Win95 && task.front { 1. } else { 0. };
        let has_title = r.w >= 60.;
        let x = if has_title { r.x + 8. } else { (r.x + (r.w - SMALL_ICON) / 2.).round() };
        let y = (r.y + (r.h - SMALL_ICON) / 2.).round() + push;
        if t.family == Family::Contrast {
            self.sign(task.icon, x, y, SMALL_ICON, s.ink, BLACK);
        } else {
            picture(self.c, t, task.icon, x, y, SMALL_ICON);
        }
        if has_title {
            let font = if task.front && t.family == Family::Win95 { t.strong } else { t.body };
            let word = rect(r.x + 30., r.y + push, r.w - 36., r.h);
            self.c.label_cut(word, task.title, font, s.ink, 0.);
        }
        if t.family == Family::Breeze {
            let color = if task.front { t.accent } else { hex(0xb8bcbf) };
            let line = rect(r.x + 4., bar.bottom() - 3., r.w - 8., 2.5);
            self.c.skin(line, &skin(color, BLACK).round(1.5));
        }
        if t.family == Family::Xfce && task.front {
            self.c.rect(rect(r.x, bar.bottom() - 2., r.w, 2.), t.accent);
        }
    }

    /// The button that opens the agent box. `key` is empty when there is no room for it.
    pub fn ask(&mut self, r: Rect, label: &str, key: &str, state: State) {
        let t = self.t;
        let s = t.ask.get(state).clone();
        self.c.skin(r, &s);
        line_icon(self.c, t, "sparkles", r.x + 10., (r.y + (r.h - 15.) / 2.).round(), 15., s.ink);
        let word = rect(r.x + 31., r.y, r.w, r.h);
        let end = self.c.label(word, label, t.strong, s.ink, 0.);
        if !key.is_empty() {
            let ink = s.ink.mix(behind(&s.fill), 0.18);
            self.c.label(rect(end + 8., r.y, r.w, r.h), key, t.small, ink, 0.);
        }
    }

    pub fn clock(&mut self, r: Rect, clock: &str) {
        let t = self.t;
        let font = t.clock_font();
        if t.is_classic() {
            self.c.skin(r, &t.tray);
            let ink = if t.family == Family::Win95 { t.text } else { t.tray.ink };
            self.c.label(r, clock, font, ink, 0.5);
        } else {
            self.c.label(r, clock, font, t.bar.ink, 0.5);
        }
    }

    /// An icon on the bar, such as undo.
    pub fn bar_icon(&mut self, r: Rect, icon: &str, state: State) {
        let t = self.t;
        let ink = if t.family == Family::Xp { WHITE } else { t.bar.ink };
        let ink = match state {
            State::Off if t.family == Family::Xp => ink.a(45),
            State::Off => ink.mix(behind(&t.bar.fill), 0.65),
            _ => ink,
        };
        if matches!(state, State::Hover | State::Down) {
            let radius = t.task.normal.radius[0].min(r.h / 2.);
            self.c.skin(
                r,
                &skin(ink.a(if state == State::Down { 22 } else { 12 }), ink).round(radius),
            );
        }
        self.icon(icon, r, ink);
    }

    pub fn dock(&mut self, r: Rect) {
        self.c.skin(r, &self.t.tray);
    }

    /// A picture in the dock. A dot says that the app runs.
    pub fn dock_icon(&mut self, r: Rect, icon: &str, runs: bool, state: State) {
        let y = r.y + if state == State::Hover { 1. } else { 5. };
        if state == State::Down {
            self.c.fade(0.7);
        }
        picture(self.c, self.t, icon, r.x, y, r.w);
        if state == State::Down {
            self.c.unfade();
        }
        if runs {
            let dot = rect(r.x + r.w / 2. - 2., r.bottom() - 7., 4., 4.);
            self.c.skin(dot, &skin(hex(0x1f2430), BLACK).round(2.));
        }
    }
}

/// One color for what is behind a text, to make the text fainter.
pub(super) fn behind(fill: &Fill) -> Rgba {
    match fill {
        Fill::Solid(color) => Rgba(color.0, color.1, color.2, 255),
        Fill::Down(stops) | Fill::Across(stops) | Fill::Diagonal(stops) => {
            stops.get(stops.len() / 2).map_or(WHITE, |stop| stop.1)
        }
        Fill::Dots { paper, .. } | Fill::Lines { paper, .. } => *paper,
        Fill::None => WHITE,
    }
}

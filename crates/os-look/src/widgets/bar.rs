//! The bar of the desktop.

use super::dock::DOCK_BELOW;
use super::*;
use crate::text::{Font, measure};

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
        Bar::Dock => rect(0., bar.bottom(), w, h - bar.h - t.dock_h() - DOCK_BELOW * 2.),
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

/// A window on the bar.
#[derive(Debug, Clone, Copy)]
pub struct Task<'a> {
    pub icon: &'a str,
    pub title: &'a str,
    /// The window is in front.
    pub front: bool,
    /// The window is not on the screen.
    pub away: bool,
    /// Something happened there that the person has not seen.
    pub news: bool,
    /// How many new things wait in the window.
    pub waiting: usize,
}

impl Theme {
    fn start_font(&self) -> Font {
        if self.family == Family::Xp { self.title.size(self.text_size(17.)) } else { self.strong }
    }

    fn start_logo(&self) -> f32 {
        let usual = match self.family {
            Family::Win95 => 16.,
            Family::Xfce => 18.,
            Family::Mac => 20.,
            _ => 22.,
        };
        (usual * self.sizes.taskbar).round()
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
            return self.text_size(150.);
        }
        let w = (measure(title, self.body) + 30. + self.small_icon()).ceil();
        w.clamp(self.text_size(108.), self.text_size(200.))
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
            Family::Xp => self.tall(24.).min(inner.h),
            Family::Win95 => inner.h,
            _ => inner.h.min(self.tall(34.)),
        }
    }

    pub fn ask_w(&self, label: &str, key: &str) -> f32 {
        let key_w = if key.is_empty() { 0. } else { measure(key, self.small) + 8. };
        (measure(label, self.strong) + key_w + 31. + self.ask_icon()).ceil()
    }

    fn ask_icon(&self) -> f32 {
        self.icon_size(15.)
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
        inner.h.min(self.square(if self.family == Family::Mac { 24. } else { 32. }))
    }
}

impl Ui<'_> {
    pub fn bar(&mut self, r: Rect) {
        let t = self.theme;
        self.canvas.skin(r, &t.bar);
        match t.family {
            Family::Pop | Family::Manga | Family::Contrast => {
                self.canvas.rect(rect(r.x, r.y - 1., r.w, 2.5), t.text);
            }
            Family::Shadcn => self.canvas.rect(rect(r.x, r.y, r.w, self.canvas.hair(1.)), t.line),
            _ => {}
        }
    }

    pub fn start(&mut self, r: Rect, label: &str, state: State) {
        let t = self.theme;
        let s = t.start.get(state).clone();
        self.canvas.skin(r, &s);
        let (font, logo) = (t.start_font(), t.start_logo());
        let push = if t.family == Family::Win95 && state == State::On { 1. } else { 0. };
        let x = r.x + t.start_space().0 + push;
        let y = (r.y + (r.h - logo) / 2.).round() + push;
        match t.family {
            Family::Manga => logo_mark(self.canvas, x, y, logo, s.ink, t.text),
            Family::Upstream => self.small_picture("salmos", x, y, logo, None),
            Family::Mac => return logo_mark(self.canvas, x, y, logo, t.text, hex(0xe8e8ee)),
            _ => self.small_picture("salmos", x, y, logo, (state == State::On).then_some(&s)),
        }
        let gap = if t.family == Family::Win95 { 3. } else { 6. };
        let word = rect(x + logo + gap, r.y + push, r.right() - x - logo - gap, r.h);
        if word.w < measure(label, font) - 1. {
            return;
        }
        if t.family == Family::Xp {
            self.canvas.label(word.shift(1., 1.), label, font, BLACK.alpha(45), 0.);
        }
        self.canvas.label(word, label, font, s.ink, 0.);
    }

    /// `r` is the button, `bar` the whole bar.
    pub fn task(&mut self, r: Rect, bar: Rect, task: Task, state: State) {
        let t = self.theme;
        let mut s = t.task.get(state).clone();
        if task.away {
            s.ink = s.ink.mix(behind(&t.bar.fill), 0.3);
        }
        self.canvas.skin(r, &s);
        let push = if t.family == Family::Win95 && task.front { 1. } else { 0. };
        let has_title = r.w >= 60.;
        let icon = t.small_icon();
        let x = if has_title { r.x + 8. } else { (r.x + (r.w - icon) / 2.).round() };
        let y = (r.y + (r.h - icon) / 2.).round() + push;
        if t.family == Family::Contrast {
            self.sign(task.icon, x, y, icon, s.ink, BLACK);
        } else {
            self.small_picture(task.icon, x, y, icon, Some(&s));
        }
        if task.news {
            self.news(rect(x, y, icon, icon));
        }
        let mut title_w = r.w - icon - 20.;
        if task.waiting > 0 && has_title {
            title_w -= badge_w(t, task.waiting) + 6.;
            self.badge(r.right() - 8., r.y + r.h / 2. + push, task.waiting);
        } else if task.waiting > 0 {
            self.badge(r.right() - 1., r.y + 8., task.waiting);
        }
        if has_title {
            let font = if task.front && t.family == Family::Win95 { t.strong } else { t.body };
            let word = rect(r.x + icon + 14., r.y + push, title_w, r.h);
            self.canvas.label_cut(word, task.title, font, s.ink, 0.);
        }
        if t.family == Family::Breeze {
            let color = if task.front { t.accent } else { hex(0xb8bcbf) };
            let line = rect(r.x + 4., bar.bottom() - 3., r.w - 8., 2.5);
            self.canvas.skin(line, &skin(color, BLACK).round(1.5));
        }
        if t.family == Family::Xfce && task.front {
            self.canvas.rect(rect(r.x, bar.bottom() - 2., r.w, 2.), t.accent);
        }
    }

    /// The button that opens the agent box. `key` is empty when there is no room for it. `is_loud`
    /// for what the person should notice.
    pub fn ask(&mut self, r: Rect, label: &str, key: &str, is_loud: bool, state: State) {
        let t = self.theme;
        let s = if is_loud { &t.fix } else { t.ask.get(state) }.clone();
        self.canvas.skin(r, &s);
        let icon = t.ask_icon();
        let y = (r.y + (r.h - icon) / 2.).round();
        line_icon(self.canvas, t, "sparkles", r.x + 10., y, icon, s.ink);
        let word = rect(r.x + 16. + icon, r.y, r.w, r.h);
        let end = self.canvas.label(word, label, t.strong, s.ink, 0.);
        if !key.is_empty() {
            let ink = s.ink.mix(behind(&s.fill), 0.18);
            self.canvas.label(rect(end + 8., r.y, r.w, r.h), key, t.small, ink, 0.);
        }
    }

    pub fn clock(&mut self, r: Rect, clock: &str) {
        let t = self.theme;
        let font = t.clock_font();
        if t.is_classic() {
            self.canvas.skin(r, &t.tray);
            let ink = if t.family == Family::Win95 { t.text } else { t.tray.ink };
            self.canvas.label(r, clock, font, ink, 0.5);
        } else {
            self.canvas.label(r, clock, font, t.bar.ink, 0.5);
        }
    }

    /// An icon on the bar, such as undo.
    pub fn bar_icon(&mut self, r: Rect, icon: &str, state: State) {
        let t = self.theme;
        let ink = if t.family == Family::Xp { WHITE } else { t.bar.ink };
        let ink = match state {
            State::Off if t.family == Family::Xp => ink.alpha(45),
            State::Off => ink.mix(behind(&t.bar.fill), 0.65),
            _ => ink,
        };
        if matches!(state, State::Hover | State::Down) {
            let radius = t.task.normal.radius[0].min(r.h / 2.);
            self.canvas.skin(
                r,
                &skin(ink.alpha(if state == State::Down { 22 } else { 12 }), ink).round(radius),
            );
        }
        self.icon(icon, r, ink);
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

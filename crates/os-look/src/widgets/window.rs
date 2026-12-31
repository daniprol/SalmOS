//! Windows: the frame, the title and its buttons.

use vello_cpu::kurbo::BezPath;

use super::*;
use crate::text::measure;

/// What a button in the title does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Minimize,
    /// Fill the screen, or go back.
    Zoom,
    Close,
}

/// The parts of a window. What is drawn and what is clicked are the same boxes.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowBoxes {
    pub title: Rect,
    pub buttons: Vec<(Act, Rect)>,
    /// The room for the app.
    pub content: Rect,
}

/// `plain` windows ask something. They have no buttons in the title.
pub fn window_boxes(t: &Theme, r: Rect, plain: bool) -> WindowBoxes {
    let line = t.window.border.0;
    let title = match t.family {
        Family::Xp => rect(r.x, r.y, r.w, t.title_h + 1.),
        Family::Win95 => rect(r.x + 3., r.y + 3., r.w - 6., t.title_h),
        _ => rect(r.x + line, r.y + line, r.w - line * 2., t.title_h),
    };
    let side = if t.family == Family::Win95 { 4. } else { line };
    let top = title.bottom() + below_title(t);
    let content =
        rect(r.x + side, top, (r.w - side * 2.).max(0.), (r.bottom() - side - top).max(0.));
    WindowBoxes { title, buttons: if plain { Vec::new() } else { buttons(t, title) }, content }
}

fn below_title(t: &Theme) -> f32 {
    match t.family {
        Family::Win95 | Family::Shadcn | Family::Breeze => 1.,
        Family::Contrast => 2.,
        Family::Pop => 2.5,
        _ => 0.,
    }
}

fn buttons(t: &Theme, title: Rect) -> Vec<(Act, Rect)> {
    if t.caption == Caption::Lights {
        let (side, step) = (t.control_size(12.), t.control_size(20.));
        let y = title.y + title.h / 2. - side / 2.;
        let at = |i: f32| rect(title.x + 8. + i * step, y, side, side);
        return vec![(Act::Close, at(0.)), (Act::Minimize, at(1.)), (Act::Zoom, at(2.))];
    }
    let (w, h, gap, end) = match t.family {
        Family::Win95 => (16., 14., 0., 2.),
        Family::Xp => (21., 21., 2., 6.),
        Family::Breeze => (18., 18., 7., 7.),
        Family::Material => (28., 28., 4., 8.),
        Family::Pop => (22., 22., 6., 8.),
        Family::Manga => (28., 28., 0., 2.),
        Family::Xfce => (22., 20., 2., 5.),
        _ => (26., 26., 2., 8.),
    };
    let w = t.control_size(w);
    let h = if t.family == Family::Manga { title.h } else { t.control_size(h).min(title.h) };
    let lower = if t.family == Family::Xp { 1. } else { 0. };
    let y = (title.y + (title.h - h) / 2.).round() + lower;
    let mut x = title.right() - end;
    let mut list = Vec::new();
    for act in [Act::Close, Act::Zoom, Act::Minimize] {
        x -= w;
        list.push((act, rect(x, y, w, h)));
        x -= gap;
        if act == Act::Close && t.family == Family::Win95 {
            x -= 2.;
        }
    }
    list
}

/// What a window's title says, and how it stands.
#[derive(Debug, Clone, Copy)]
pub struct Title<'a> {
    pub text: &'a str,
    pub icon: &'a str,
    /// Themes with many title colours give each app its own.
    pub color: usize,
    pub hovered: Option<Act>,
    /// The place of the mark of an app that an agent changed, see [`title_mark`].
    pub mark: Option<Rect>,
    /// What the agent changed just now, on a label around the mark. It grows out of it, from 0 to 1.
    pub news: Option<(&'a [String], f32)>,
}

/// Between the words of a title and the mark behind them.
const BEFORE_MARK: f32 = 7.;
/// The usual side of that mark.
const MARK: f32 = 14.;

/// The place behind the words of a title for the mark of an app that an agent changed.
pub fn title_mark(t: &Theme, parts: &WindowBoxes, words: &str) -> Rect {
    let room = title_room(t, parts, true);
    let side = t.icon_size(MARK);
    let width = measure(words, t.title).min(room.w).max(0.);
    let start = if t.title_center { room.x + (room.w - width) / 2. } else { room.x };
    let x = (start + width + BEFORE_MARK).round();
    rect(x, (room.y + (room.h - side) / 2.).round(), side, side)
}

/// Around the mark in its label.
const BESIDE: f32 = 5.;

/// The label around the mark, with as many of the last words as there is room for. Without any, it is only around the
/// mark. It opens with `strength`, from 0 to 1.
pub fn title_label(
    t: &Theme,
    parts: &WindowBoxes,
    mark: Rect,
    words: &[String],
    strength: f32,
) -> (Rect, String) {
    let h = (mark.h + BESIDE * 2.).min(parts.title.h - 4.);
    let y = (mark.y + (mark.h - h) / 2.).round();
    let buttons = parts.buttons.iter().map(|b| b.1.x).filter(|x| *x > mark.x);
    let end = buttons.fold(parts.title.right(), f32::min) - BESIDE;
    let (x, closed) = (mark.x + BESIDE * (strength - 1.), mark.w + BESIDE * 2.);
    let mut shown = (0..words.len()).map(|first| words[first..].join(", "));
    let words = shown.find(|words| x + closed + words_w(t, words) <= end).unwrap_or_default();
    let w = closed + words_w(t, &words) * strength;
    (rect(x, y, w, h), words)
}

fn words_w(t: &Theme, words: &str) -> f32 {
    if words.is_empty() { 0. } else { measure(words, t.small).ceil() + BESIDE + 2. }
}

/// Where the icon of a title begins, and the space between it and the words.
fn before_words(t: &Theme) -> (f32, f32) {
    match t.family {
        Family::Win95 => (3., 3.),
        Family::Xp => (8., 5.),
        Family::Upstream => (15., 9.),
        Family::Manga | Family::Pop | Family::Material | Family::Shadcn => (12., 9.),
        _ => (9., 9.),
    }
}

/// How much lower the words of a title are than its middle.
fn lower(t: &Theme) -> f32 {
    if t.family == Family::Xp { 1. } else { 0. }
}

/// The room for the words of a title, without that for the mark if there is one.
fn title_room(t: &Theme, parts: &WindowBoxes, has_mark: bool) -> Rect {
    let WindowBoxes { title: bar, buttons, .. } = parts;
    let (left, between) = before_words(t);
    let before = left + t.small_icon();
    let first = buttons.iter().map(|b| b.1.x).fold(bar.right(), f32::min);
    let last = buttons.iter().map(|b| b.1.right()).fold(bar.x, f32::max);
    let mark = if has_mark { BEFORE_MARK + t.icon_size(MARK) } else { 0. };
    if t.title_center {
        // As far from both sides, so that the title is in the middle of the window.
        let side = if t.caption == Caption::Lights { last - bar.x } else { bar.right() - first };
        let side = side.max(before) + 8. + mark;
        rect(bar.x + side, bar.y + lower(t), bar.w - side * 2., bar.h)
    } else {
        let start = bar.x + before + between;
        rect(start, bar.y + lower(t), first - 6. - mark - start, bar.h)
    }
}

impl Ui<'_> {
    /// The frame and the title. `self.front` says whether the window is in front.
    pub fn window(&mut self, r: Rect, parts: &WindowBoxes, title: Title) {
        let t = self.theme;
        self.canvas.skin(r, if self.front { &t.window } else { &t.window_off });
        let look = if self.front { &t.titles[title.color % t.titles.len()] } else { &t.title_off };
        let bar = parts.title;
        let round = match t.family {
            Family::Xp => 8.,
            _ => (t.window.radius[0] - t.window.border.0).max(0.),
        };
        self.canvas.skin(bar, &look.clone().corners([round, round, 0., 0.]));
        self.title_line(bar);
        for (act, b) in &parts.buttons {
            self.title_button(*act, *b, look.ink, title.hovered == Some(*act));
        }
        self.title_text(parts, look, title);
    }

    /// Between the title and the content.
    fn title_line(&mut self, bar: Rect) {
        let t = self.theme;
        let (width, color) = match t.family {
            Family::Mac => (1., hex(if self.front { 0xb2b2b2 } else { 0xd8d8d8 })),
            Family::Pop => (2.4, t.text),
            Family::Breeze => (1., hex(0xcdd0d2)),
            Family::Manga if !self.front => (2., t.text),
            Family::Contrast => (2., if self.front { t.accent } else { WHITE }),
            Family::Shadcn => (1., t.line),
            _ => return,
        };
        let width = self.canvas.hair(width);
        let up = if matches!(t.family, Family::Mac | Family::Manga) { width } else { 0. };
        self.canvas.rect(rect(bar.x, bar.bottom() - up, bar.w, width), color);
    }

    fn title_text(&mut self, parts: &WindowBoxes, look: &Skin, title: Title) {
        let t = self.theme;
        let bar = parts.title;
        let x = bar.x + before_words(t).0;
        let icon = t.small_icon();
        let y = (bar.y + lower(t) + (bar.h - icon) / 2.).round();
        if t.family == Family::Manga && !self.front {
            // White paper behind the words, so that the dots don't disturb them.
            let words = self.canvas.measure(title.text, t.title) + 24. + icon;
            let w = title.mark.map_or(words, |mark| mark.right() - bar.x);
            self.canvas.rect(rect(bar.x, bar.y, w.min(bar.w) + 8., bar.h - 2.), WHITE);
        }
        let back = match look.fill {
            Fill::Solid(color) => color,
            _ => WHITE,
        };
        match t.family {
            Family::Mac => {}
            Family::Material | Family::Manga | Family::Contrast => {
                self.sign(title.icon, x, y, icon, look.ink, back)
            }
            _ => self.small_picture(title.icon, x, y, icon, Some(look)),
        }
        let room = title_room(t, parts, title.mark.is_some());
        if t.family == Family::Xp && self.front {
            let shade = hex(0x0a1f6b).alpha(75);
            self.canvas.label_cut(room.shift(1., 1.), title.text, t.title, shade, 0.);
        }
        let align = if t.title_center { 0.5 } else { 0. };
        self.canvas.label_cut(room, title.text, t.title, look.ink, align);
        if let Some(mark) = title.mark {
            // The open label has its own.
            if title.news.is_none_or(|(_, strength)| strength < 1.) {
                self.sign("sparkles", mark.x, mark.y, mark.w, look.ink, back);
            }
            if let Some((words, strength)) = title.news.filter(|(_, strength)| *strength > 0.) {
                self.title_news(parts, mark, words, strength);
            }
        }
    }

    /// The label for what the agent changed.
    fn title_news(&mut self, parts: &WindowBoxes, mark: Rect, words: &[String], strength: f32) {
        let t = self.theme;
        let strength = if t.family == Family::Contrast { 1. } else { strength };
        let (label, words) = title_label(t, parts, mark, words, strength);
        // It moves a little away from the words of the title.
        let mark = mark.shift(BESIDE * strength, 0.);
        let round = if t.button.normal.radius[0] > 0. { label.h / 2. } else { 0. };
        self.canvas.fade(strength);
        self.canvas.skin(label, &skin(t.agent, t.on_agent).round(round));
        self.sign("sparkles", mark.x, mark.y, mark.w, t.on_agent, t.agent);
        self.canvas.clip(label, [round; 4]);
        let x = mark.right() + BESIDE - 1.;
        let place = rect(x, label.y, words_w(t, &words), label.h);
        self.canvas.label(place, &words, t.small, t.on_agent, 0.);
        self.canvas.unclip();
        self.canvas.unfade();
    }

    fn title_button(&mut self, act: Act, b: Rect, ink: Rgba, hovered: bool) {
        let t = self.theme;
        if t.caption == Caption::Lights {
            return self.light(act, b, hovered);
        }
        let states = if act == Act::Close { &t.close } else { &t.min };
        let mut s = states.get(if hovered { State::Hover } else { State::Normal }).clone();
        if matches!(s.fill, Fill::None) {
            s.ink = ink;
        }
        let faded = !self.front && !hovered && t.family == Family::Xp;
        if faded {
            self.canvas.fade(0.6);
        }
        self.canvas.skin(b, &s);
        if faded {
            self.canvas.unfade();
        }
        self.title_sign(act, b, s.ink);
    }

    /// One of three round lights. It shows its sign under the mouse.
    fn light(&mut self, act: Act, b: Rect, hovered: bool) {
        let (fill, rim, sign) = match act {
            Act::Close => (0xff5f57, 0xe0443e, "M8 8L16 16M16 8L8 16"),
            Act::Minimize => (0xffbd2e, 0xdea123, "M7 12h10"),
            Act::Zoom => (0x28c940, 0x1aab29, "M12 7v10M7 12h10"),
        };
        let (fill, rim) = if self.front || hovered { (fill, rim) } else { (0xdcdcdc, 0xc6c6c6) };
        let (x, y) = (b.x + b.w / 2., b.y + b.h / 2.);
        let size = b.w / 12.;
        self.dot(x, y, 6. * size, &hex(rim).into());
        self.dot(x, y, 5.4 * size, &two(hex(fill).mix(WHITE, 0.12), hex(fill)));
        if hovered {
            self.line(sign, b.x, b.y, 0.5 * size, 1.3 * size, BLACK.alpha(65));
        }
    }

    fn title_sign(&mut self, act: Act, b: Rect, ink: Rgba) {
        let k = self.theme.sizes.controls;
        // A box on the button, in the pixels of the usual size.
        let at = |x: f32, y: f32, w: f32, h: f32| rect(b.x + x * k, b.y + y * k, w * k, h * k);
        match (self.theme.family, act) {
            (Family::Win95, Act::Minimize) => self.canvas.rect(at(4., 9., 6., 2.), ink),
            (Family::Win95, Act::Zoom) => {
                self.canvas.ring(at(3., 2., 9., 9.), [0.; 4], k, &ink.into());
                self.canvas.rect(at(3., 2., 9., 2.), ink);
            }
            (Family::Win95, Act::Close) => {
                for i in 0..7 {
                    let i = i as f32;
                    self.canvas.rect(at(4. + i, 3. + i, 2., 1.), ink);
                    self.canvas.rect(at(10. - i, 3. + i, 2., 1.), ink);
                }
            }
            (Family::Xp, Act::Minimize) => self.canvas.rect(at(5., 13., 7., 3.), ink),
            (Family::Xp, Act::Zoom) => {
                self.canvas.ring(at(5., 5., 11., 11.), [0.; 4], k, &ink.into());
                self.canvas.rect(at(5., 5., 11., 3.), ink);
            }
            (Family::Xp, Act::Close) => {
                self.line("M0 0L9 9M9 0L0 9", b.x + 6. * k, b.y + 6. * k, k, 2.2 * k, ink);
            }
            (family, _) => {
                let size = match family {
                    Family::Breeze => 12.,
                    Family::Material => 18.,
                    Family::Pop => 14.,
                    _ => 15.,
                };
                let width = match family {
                    Family::Pop | Family::Manga | Family::Contrast => 2.4,
                    Family::Material => 2.,
                    _ => 1.5,
                };
                let size = size * k;
                let q = b.middle(size, size);
                let sign = match act {
                    Act::Minimize => "M4 12h16",
                    Act::Zoom => "M5 5h14v14h-14z",
                    Act::Close => "M5 5L19 19M19 5L5 19",
                };
                self.line(sign, q.x, q.y, size / 24., width * k, ink);
            }
        }
    }

    /// A few strokes, written as an SVG path.
    pub(super) fn line(&mut self, d: &'static str, x: f32, y: f32, k: f32, width: f32, ink: Rgba) {
        let path: BezPath = crate::icons::path(d);
        self.canvas.stroke(&path, x, y, k, width, ink);
    }

    /// Keeps what an app draws inside of the round corners of its window.
    pub fn inside(&mut self, content: Rect) {
        let line = self.theme.window.border.0;
        let [_, _, right, left] = self.theme.window.radius;
        self.canvas.clip(content, [0., 0., (right - line).max(0.), (left - line).max(0.)]);
    }
}

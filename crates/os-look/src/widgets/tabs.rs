//! Tabs: a card file, a row of joined buttons, or words with a line below.

use super::*;
use crate::text::measure;

/// Where the tabs are, and the room for their page.
pub fn tab_boxes(t: &Theme, r: Rect, labels: &[String]) -> (Vec<Rect>, Rect) {
    let (pad, least) = match t.family {
        Family::Win95 | Family::Xp => (9., 0.),
        Family::Material => (18., 84.),
        _ => (13., 0.),
    };
    let edge = strip_edge(t);
    let widths = labels.iter().map(|label| (measure(&t.caps(label), t.control) + pad * 2.).ceil());
    let mut widths: Vec<f32> = widths.map(|w| w.max(least)).collect();
    // Many tabs move together, but the words stay apart.
    let too_wide = widths.iter().sum::<f32>() + edge * 2. - r.w;
    if too_wide > 0. {
        let less = (too_wide / widths.len() as f32).ceil().min(pad * 2. - 8.);
        widths.iter_mut().for_each(|w| *w -= less);
    }
    let (mut x, y, h) = match t.tabs {
        Tabs::Sheet => (r.x + 2., r.y, t.control_h),
        Tabs::Segmented if t.family == Family::Mac => {
            (r.x + ((r.w - widths.iter().sum::<f32>()) / 2.).max(0.).round(), r.y, t.control_h)
        }
        Tabs::Segmented if edge == 0. => (r.x, r.y, t.control_h),
        Tabs::Segmented => (r.x + edge, r.y + edge, t.control_h + 2. - edge * 2.),
        Tabs::Underline => (r.x, r.y, t.tall(44.)),
    };
    let mut boxes = Vec::new();
    for w in widths {
        boxes.push(rect(x, y, w, h));
        x += w;
    }
    let page = match t.tabs {
        Tabs::Sheet => {
            let page = sheet(r, h);
            rect(page.x, page.y + 1., page.w, page.h - 1.).inset(t.pad)
        }
        _ => {
            let top = y + h + edge + t.gap;
            rect(r.x, top, r.w, (r.bottom() - top).max(0.))
        }
    };
    (boxes, page)
}

/// The space between the strip of a segmented control and the buttons in it.
fn strip_edge(t: &Theme) -> f32 {
    match (t.tabs, t.family) {
        (Tabs::Segmented, Family::Mac | Family::Manga) => 0.,
        (Tabs::Segmented, Family::Shadcn) => 3.,
        (Tabs::Segmented, _) => 4.,
        _ => 0.,
    }
}

/// The page of a card file. It starts at the foot of the tabs.
fn sheet(r: Rect, tab_h: f32) -> Rect {
    rect(r.x, r.y + tab_h - 1., r.w, r.h - tab_h + 1.)
}

impl Ui<'_> {
    /// `r` is the whole widget, with its page.
    pub fn tabs(&mut self, r: Rect, boxes: &[Rect], labels: &[String], on: usize) {
        let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else { return };
        match self.theme.tabs {
            Tabs::Sheet => {
                self.canvas.skin(sheet(r, first.h), &self.theme.page);
                // The chosen tab covers its neighbours.
                let (chosen, others): (Vec<usize>, Vec<usize>) =
                    (0..boxes.len()).partition(|i| *i == on);
                for i in others.into_iter().chain(chosen) {
                    self.card(boxes[i], &labels[i], i == on);
                }
            }
            Tabs::Segmented => {
                let all = rect(first.x, first.y, last.right() - first.x, first.h);
                self.canvas.skin(all.grow(strip_edge(self.theme)), &self.theme.tab_strip);
                for (i, (b, label)) in boxes.iter().zip(labels).enumerate() {
                    self.segment(*b, label, i, on, boxes.len());
                }
            }
            Tabs::Underline => {
                let line = self.canvas.hair(1.);
                self.canvas.rect(rect(r.x, first.bottom() - line, r.w, line), self.theme.line);
                for (i, (b, label)) in boxes.iter().zip(labels).enumerate() {
                    let ink = self.theme.tab.get(state(i == on)).ink;
                    let label = self.theme.caps(label);
                    self.canvas.label(*b, &label, self.theme.control, ink, 0.5);
                    if i == on {
                        self.canvas.rect(rect(b.x, b.bottom() - 2., b.w, 2.), self.theme.accent);
                    }
                }
            }
        }
    }

    fn card(&mut self, b: Rect, label: &str, on: bool) {
        let t = self.theme;
        let foot = if t.family == Family::Win95 { 1. } else { 0. };
        let b = if on {
            rect(b.x - 2., b.y, b.w + 4., b.h + 1.)
        } else {
            rect(b.x, b.y + 2., b.w, b.h - 2. - foot)
        };
        let s = t.tab.get(state(on)).clone();
        if t.family == Family::Win95 {
            self.bevelled_card(b, on);
        } else {
            self.canvas.skin(b, &s);
            if on {
                // Open the line between the tab and its page, and colour the top.
                let page = match &t.page.fill {
                    Fill::Down(stops) => stops[0].1,
                    Fill::Solid(color) => *color,
                    _ => WHITE,
                };
                self.canvas.rect(rect(b.x + 1., b.bottom() - 1.5, b.w - 2., 2.), page);
                let cap = match t.family {
                    Family::Xp => two(hex(0xe68b2c), hex(0xffc73c)),
                    _ => t.accent.into(),
                };
                let top = skin(cap, BLACK).corners(t.tab.normal.radius);
                self.canvas.skin(rect(b.x, b.y, b.w, 3.), &top);
            }
        }
        self.canvas.label(b, label, t.control, s.ink, 0.5);
    }

    /// Light from the left, shade at the right, and corners that are one pixel short.
    fn bevelled_card(&mut self, b: Rect, on: bool) {
        let (face, shade) = (hex(0xc0c0c0), hex(0x808080));
        self.canvas.rect(rect(b.x + 1., b.y + 1., b.w - 2., b.h - 1.), face);
        self.canvas.rect(rect(b.x, b.y + 2., 1., b.h - 2.), WHITE);
        self.canvas.rect(rect(b.x + 1., b.y + 1., 1., 1.), WHITE);
        self.canvas.rect(rect(b.x + 2., b.y, b.w - 4., 1.), WHITE);
        self.canvas.rect(rect(b.right() - 1., b.y + 2., 1., b.h - 2.), BLACK);
        self.canvas.rect(rect(b.right() - 2., b.y + 1., 1., 1.), BLACK);
        self.canvas.rect(rect(b.right() - 2., b.y + 2., 1., b.h - 2.), shade);
        if on {
            self.canvas.rect(rect(b.x + 1., b.bottom() - 1., b.w - 3., 2.), face);
        }
    }

    fn segment(&mut self, b: Rect, label: &str, i: usize, on: usize, count: usize) {
        let s = self.theme.tab.get(state(i == on)).clone();
        let ink = s.ink;
        if self.is(Family::Mac) {
            let (left, right) =
                (if i == 0 { 4. } else { 0. }, if i + 1 == count { 4. } else { 0. });
            if i == on {
                self.canvas.skin(b, &s.corners([left, right, right, left]).line(1., hex(0x2f7fe6)));
            } else if i > 0 && i != on + 1 {
                self.canvas
                    .rect(rect(b.x, b.y + 1., self.canvas.hair(1.), b.h - 2.), hex(0xc9c9c9));
            }
        } else {
            self.canvas.skin(b, &s);
        }
        self.canvas.label(b, label, self.theme.control, ink, 0.5);
    }
}

fn state(on: bool) -> State {
    if on { State::On } else { State::Normal }
}

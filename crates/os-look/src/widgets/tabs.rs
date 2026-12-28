//! Tabs: a card file, a row of joined buttons, or words with a line below.

use super::*;
use crate::text::measure;

/// The side of the cross on a tab, and the space after it.
const CROSS: f32 = 16.;
const AFTER_CROSS: f32 = 5.;
/// Tabs that can be closed get narrower down to this, and then their words are cut.
const LEAST_W: f32 = 64.;

/// Where the cross of a tab is.
pub fn tab_cross(t: &Theme, tab: Rect) -> Rect {
    let size = t.control_size(CROSS);
    rect(tab.right() - AFTER_CROSS - size, (tab.y + (tab.h - size) / 2.).round(), size, size)
}

/// The part of a tab before its cross.
fn words_box(t: &Theme, tab: Rect) -> Rect {
    let left = tab.x + 7.;
    rect(left, tab.y, (tab_cross(t, tab).x - left - 2.).max(0.), tab.h)
}

/// Where the tabs are, and the room for their page. `closable`: each has a cross at its end.
pub fn tab_boxes(t: &Theme, r: Rect, labels: &[String], closable: bool) -> (Vec<Rect>, Rect) {
    let (pad, least) = match t.family {
        Family::Win95 | Family::Xp => (9., 0.),
        Family::Material => (18., 84.),
        _ => (13., 0.),
    };
    let edge = strip_edge(t);
    let cross = if closable { t.control_size(CROSS) } else { 0. };
    let words = |label: &String| (measure(&t.caps(label), t.control) + pad * 2.).ceil();
    let widths = labels.iter().map(|label| words(label) + cross);
    let mut widths: Vec<f32> = widths.map(|w| w.max(least)).collect();
    // Many tabs move together, but the words stay apart.
    let too_wide = widths.iter().sum::<f32>() + edge * 2. - r.w;
    if too_wide > 0. {
        let less = (too_wide / widths.len() as f32).ceil();
        if closable {
            // Those of a card file start a little to the right.
            share_out(&mut widths, r.w - edge * 2. - if t.tabs == Tabs::Sheet { 4. } else { 0. });
        } else {
            widths.iter_mut().for_each(|w| *w -= less.min(pad * 2. - 8.));
        }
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

/// Makes the widest ones narrower until all fit, or until all have the least width.
fn share_out(widths: &mut [f32], room: f32) {
    let mut sorted = widths.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut left = room;
    let mut most = LEAST_W;
    for (index, w) in sorted.iter().enumerate() {
        most = (left / (sorted.len() - index) as f32).floor();
        if *w > most {
            break;
        }
        left -= w;
    }
    widths.iter_mut().for_each(|w| *w = w.min(most.max(LEAST_W)));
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
    /// `r` is the whole widget, with its page. `cross`: the tabs can be closed, and the mouse is on this cross.
    pub fn tabs(
        &mut self,
        r: Rect,
        boxes: &[Rect],
        labels: &[String],
        on: usize,
        cross: Option<Option<usize>>,
    ) {
        self.tab_shapes(r, boxes, labels, on, cross.is_some());
        let Some(pointed) = cross else { return };
        for (index, tab) in boxes.iter().enumerate() {
            let place = tab_cross(self.theme, *tab);
            let ink = self.theme.tab.get(state(index == on)).ink;
            if pointed == Some(index) {
                let round = if self.theme.is_classic() { 0. } else { 4. };
                self.canvas.skin(place, &skin(ink.alpha(18), ink).round(round));
            }
            self.icon("x", place.inset(3.), ink);
        }
    }

    fn tab_shapes(&mut self, r: Rect, boxes: &[Rect], labels: &[String], on: usize, cut: bool) {
        let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else { return };
        match self.theme.tabs {
            Tabs::Sheet => {
                self.canvas.skin(sheet(r, first.h), &self.theme.page);
                // The chosen tab covers its neighbours.
                let (chosen, others): (Vec<usize>, Vec<usize>) =
                    (0..boxes.len()).partition(|i| *i == on);
                for i in others.into_iter().chain(chosen) {
                    self.card(boxes[i], &labels[i], i == on, cut);
                }
            }
            Tabs::Segmented => {
                let all = rect(first.x, first.y, last.right() - first.x, first.h);
                self.canvas.skin(all.grow(strip_edge(self.theme)), &self.theme.tab_strip);
                for (i, (b, label)) in boxes.iter().zip(labels).enumerate() {
                    self.segment(*b, i, on, boxes.len());
                    self.tab_words(*b, label, i == on, cut);
                }
            }
            Tabs::Underline => {
                let line = self.canvas.hair(1.);
                self.canvas.rect(rect(r.x, first.bottom() - line, r.w, line), self.theme.line);
                for (i, (b, label)) in boxes.iter().zip(labels).enumerate() {
                    self.tab_words(*b, &self.theme.caps(label), i == on, cut);
                    if i == on {
                        self.canvas.rect(rect(b.x, b.bottom() - 2., b.w, 2.), self.theme.accent);
                    }
                }
            }
        }
    }

    fn card(&mut self, b: Rect, label: &str, on: bool, cut: bool) {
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
        self.tab_words(b, label, on, cut);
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

    fn segment(&mut self, b: Rect, i: usize, on: usize, count: usize) {
        let s = self.theme.tab.get(state(i == on)).clone();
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
    }

    fn tab_words(&mut self, tab: Rect, label: &str, on: bool, cut: bool) {
        let ink = self.theme.tab.get(state(on)).ink;
        let font = self.theme.control;
        if cut {
            let room = words_box(self.theme, tab);
            self.canvas.label_cut(room, label, font, ink, 0.5);
        } else {
            self.canvas.label(tab, label, font, ink, 0.5);
        }
    }
}

fn state(on: bool) -> State {
    if on { State::On } else { State::Normal }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_that_can_be_closed_stay_in_their_window() {
        let names = ["main.rs", "a_file_with_a_very_long_name.rs", "lib.rs", "readme.md"];
        let labels: Vec<String> = names.map(String::from).to_vec();
        for theme in all() {
            let (tabs, _) = tab_boxes(&theme, rect(0., 0., 390., 200.), &labels, true);
            assert!(tabs[3].right() <= 390., "{} {tabs:?}", theme.id);
            // Only the long one had to give something up.
            let (free, _) = tab_boxes(&theme, rect(0., 0., 2000., 200.), &labels, true);
            assert!(tabs[1].w < free[1].w, "{}", theme.id);
            assert_eq!(tabs[2].w, free[2].w, "{}", theme.id);
            let cross = tab_cross(&theme, tabs[2]);
            assert!(cross.x > tabs[2].x + 20. && cross.right() < tabs[2].right(), "{}", theme.id);
        }
    }
}

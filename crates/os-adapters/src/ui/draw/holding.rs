//! What will happen with the files that the person holds over the screen: a line around whatever takes them, and
//! the words beside the mouse. The OS draws both, and the second line is always its own.

use os_core::{Target, TextStyle};
use os_look::skin::Fill;
use os_look::theme::Family;

use super::Painter;
use crate::ui::font::text_width;
use crate::ui::layout::{Placed, ScreenLayout, line_height};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::HeldFiles;

/// From the mouse to the words, so that the picture of the computer around SalmOS hides none of them.
const BESIDE_MOUSE: (i32, i32) = (18, 22);
const PAD: (i32, i32) = (12, 8);
const MOST_WORDS: i32 = 420;

impl Painter<'_> {
    pub(super) fn held(&mut self, held: &HeldFiles, layout: &ScreenLayout) {
        let theme = self.ui.theme;
        let boxes = match &held.target {
            Some(Target::Window(id)) => {
                let frame = |boxes: &&Vec<Placed>| boxes.first().is_some_and(|it| it.window == id);
                layout.windows.iter().find(frame)
            }
            Some(Target::Agent) => Some(&layout.agent_box),
            _ => None,
        };
        let around = boxes.and_then(|boxes| boxes.first()).map(|it| it.rect);
        if let Some(around) = around {
            let width = if theme.family == Family::Contrast { 4.0 } else { 3.0 };
            let ring = around.intersect(Rect::new(0, 0, layout.width, layout.height));
            self.ui.canvas.ring(ring.into(), [0.0; 4], width, &Fill::Solid(theme.accent));
        }

        let [what, with] = &held.words;
        let widest = text_width(theme.strong, what).max(text_width(theme.small, with));
        let w = (widest + 2).min(MOST_WORDS).min(layout.width - 24) + PAD.0 * 2;
        let first_h = line_height(theme, TextStyle::Strong);
        let second_h = if with.is_empty() { 0 } else { line_height(theme, TextStyle::Dim) };
        let h = first_h + second_h + PAD.1 * 2;
        let (x, y) = match (held.at, around) {
            (Some((x, y)), _) => (x + BESIDE_MOUSE.0, y + BESIDE_MOUSE.1),
            // Nobody knows where the mouse is.
            (None, Some(it)) => (it.x + centered(it.w, w), it.y + centered(it.h, h)),
            (None, None) => (centered(layout.width, w), centered(layout.height, h)),
        };
        let (x, y) = (x.min(layout.width - w - 4).max(4), y.min(layout.height - h - 4).max(4));
        self.ui.canvas.skin(Rect::new(x, y, w, h).into(), &theme.menu);
        let (left, inner) = (x + PAD.0, w - PAD.0 * 2);
        let first = Rect::new(left, y + PAD.1, inner, first_h);
        self.ui.canvas.label_cut(first.into(), what, theme.strong, theme.menu.ink, 0.0);
        let second = Rect::new(left, y + PAD.1 + first_h, inner, second_h);
        self.ui.canvas.label_cut(second.into(), with, theme.small, theme.menu.ink.alpha(75), 0.0);
    }
}

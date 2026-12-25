//! The small label that says what a button does.

use os_core::{Theme, UiNode};

use super::Placed;
use super::taskbar::is_window_button;
use crate::ui::font::{shorten, text_width};
use crate::ui::icons::ICON_SIZE;
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;

const GAP: i32 = 4;
const PAD: i32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Tooltip {
    pub text: String,
    pub rect: Rect,
}

/// The tip of a button: below it, or above it where there is no room, as at a taskbar.
pub fn tooltip_of(button: &Placed, theme: &Theme, screen: Rect) -> Option<Tooltip> {
    let UiNode::Button { tip, label, .. } = &*button.node else { return None };
    let face = theme.body_font.into();
    // The title of a window is on its button already, unless it was cut.
    let shown_w = button.rect.w - ICON_SIZE - 12;
    let is_known = is_window_button(&button.node) && tip == label;
    if tip.is_empty() || (is_known && text_width(face, label) <= shown_w) {
        return None;
    }
    let text = shorten(face, tip, screen.w - 4 - PAD * 2).into_owned();
    let (w, h) = (text_width(face, &text) + PAD * 2, if is_smooth(theme) { 16 } else { 14 });
    let x = (button.rect.x + centered(button.rect.w, w)).min(screen.w - w - 2).max(2);
    let (below, above) = (button.rect.bottom() + GAP, button.rect.y - GAP - h);
    let y = if below + h + 2 > screen.h && above >= 0 { above } else { below };
    Some(Tooltip { text, rect: Rect::new(x, y, w, h) })
}

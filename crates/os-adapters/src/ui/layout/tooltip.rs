//! The small label that says what a button does.

use os_core::UiNode;
use os_look::Theme;
use os_look::text::shorten;

use super::Placed;
use super::taskbar::is_window_button;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};

const GAP: i32 = 6;

#[derive(Debug, Clone, PartialEq)]
pub struct Tooltip {
    pub text: String,
    pub rect: Rect,
}

/// The tip of a button: below it, or above it where there is no room, as at a taskbar.
pub fn tooltip_of(button: &Placed, theme: &Theme, screen: Rect) -> Option<Tooltip> {
    let UiNode::Button { tip, label, .. } = &*button.node else { return None };
    // The title of a window is on its button already, unless it was cut.
    let shown_w = button.rect.w - 20 - px(theme.small_icon());
    let is_known = is_window_button(&button.node) && tip == label;
    if tip.is_empty() || (is_known && text_width(theme.body, label) <= shown_w) {
        return None;
    }
    let text = shorten(tip, theme.small, screen.w as f32 - 24.0).into_owned();
    let (w, h) = (px(theme.tip_w(&text)), px(theme.tip_h()));
    let x = (button.rect.x + centered(button.rect.w, w)).min(screen.w - w - 2).max(2);
    let (below, above) = (button.rect.bottom() + GAP, button.rect.y - GAP - h);
    let y = if below + h + 2 > screen.h && above >= 0 { above } else { below };
    Some(Tooltip { text, rect: Rect::new(x, y, w, h) })
}

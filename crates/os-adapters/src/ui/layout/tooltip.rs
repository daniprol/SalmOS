//! The small label that says what a button does.

use os_core::UiNode;
use os_look::Theme;
use os_look::text::shorten;

use super::taskbar::is_window_button;
use super::{Placed, ScreenLayout, numbers_of};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::ChartSpot;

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
    Some(tip_at(tip, button.rect, theme, screen))
}

/// The numbers of the bar or the point under the mouse. They are below the chart, so that they hide nothing of it.
pub fn chart_tip(
    spot: &ChartSpot,
    layout: &ScreenLayout,
    theme: &Theme,
    screen: Rect,
) -> Option<Tooltip> {
    let mut charts = layout.windows.iter().flatten().filter(|placed| placed.rect == spot.chart);
    let words = charts.find_map(|placed| Some(numbers_of(&placed.node)?.words_at(spot.index)))?;
    let below = Rect::new(spot.at.0, spot.chart.y, 1, spot.chart.h);
    (!words.is_empty()).then(|| tip_at(&words, below, theme, screen))
}

/// A tip below something, or above it.
fn tip_at(words: &str, about: Rect, theme: &Theme, screen: Rect) -> Tooltip {
    let text = shorten(words, theme.small, screen.w as f32 - 24.0).into_owned();
    let (w, h) = (px(theme.tip_w(&text)), px(theme.tip_h()));
    let x = (about.x + centered(about.w, w)).min(screen.w - w - 2).max(2);
    let (below, above) = (about.bottom() + GAP, about.y - GAP - h);
    let y = if below + h + 2 > screen.h && above >= 0 { above } else { below };
    Tooltip { text, rect: Rect::new(x, y, w, h) }
}

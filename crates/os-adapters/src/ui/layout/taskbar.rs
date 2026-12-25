//! The bar at the edge of the screen: the app `os_bar`, and at its end the Ask button and the clock,
//! which are the OS's own.

use os_core::theme::BarPlace;
use os_core::{ButtonKind, Desktop, IconName, TextStyle, Theme, UiNode};

use super::place::{Inside, Placer};
use super::size::{key_face, natural_size};
use super::{Parts, Placed, Surface, owned};
use crate::ui::agent_box::ASK;
use crate::ui::font::{LETTER, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::{DESKTOP, ViewState};

/// What opens the agent box.
pub const ASK_KEY: &str = if cfg!(target_os = "macos") { "Cmd K" } else { "Ctrl K" };
/// On a screen that is narrower than this, there is no clock and no key on the Ask button.
const NARROW: i32 = 480;
const WINDOW_W: (i32, i32) = (22, 110);
const WINDOW_GAP: i32 = 3;

pub fn taskbar_rect(theme: &Theme, screen: Rect) -> Rect {
    let h = i32::from(theme.control_h) + 8;
    let y = if theme.bar == BarPlace::Top { 0 } else { screen.h - h };
    Rect::new(0, y, screen.w, h)
}

/// The space for windows: everything but the taskbar.
pub fn work_area(theme: &Theme, w: i32, h: i32) -> Rect {
    let bar = taskbar_rect(theme, Rect::new(0, 0, w, h));
    Rect::new(0, if bar.y == 0 { bar.h } else { 0 }, w, h - bar.h)
}

/// The width of the key on the Ask button.
pub fn ask_key_width(theme: &Theme) -> i32 {
    text_width(key_face(theme), ASK_KEY) + 6
}

pub fn taskbar<'a>(
    desktop: &'a Desktop,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let rect = taskbar_rect(theme, screen);
    let inside = Inside { window: "", clip: screen, surface: Surface::MenuBar };
    let mut placer = Placer::new(theme, view);
    let nothing = UiNode::Row { gap: None, children: Vec::new() };
    let mut placed = match &desktop.bar {
        Some(bar) => {
            placer.add(bar, rect, inside, Parts::MenuBar);
            std::mem::take(&mut placer.placed)
        }
        None => {
            let mut empty = Placer::new(theme, view);
            empty.add(&nothing, rect, inside, Parts::MenuBar);
            empty.placed.into_iter().map(|bar| owned(bar, "")).collect()
        }
    };
    let (y, h) = (rect.y + 4, rect.h - 8);
    let is_wide = screen.w >= NARROW;

    // The OS's own part comes first, so that nothing in the row can push it away.
    let mut right = rect.right() - 6;
    let mut own = |node: &UiNode, rect: Rect| {
        let mut placer = Placer::new(theme, view);
        placer.place(node, rect, Inside { window: DESKTOP, ..inside });
        placed.extend(placer.placed.into_iter().map(|it| owned(it, DESKTOP)));
    };
    if is_wide && !view.clock.is_empty() {
        let clock = UiNode::text(view.clock.clone(), TextStyle::Normal);
        let w = text_width(theme.body_font.into(), &view.clock);
        right -= w;
        own(&clock, Rect::new(right, y + centered(h, LETTER), w + 2, LETTER));
        right -= 8;
    }
    let ask = ask_button(desktop, view);
    let ask_w = ask_width(&ask, is_wide, theme);
    right -= ask_w;
    own(&ask, Rect::new(right, y, ask_w, h));
    right -= 6;

    let children = desktop.bar.iter().flat_map(UiNode::children);
    let (windows, others): (Vec<_>, Vec<_>) = children.partition(|child| is_window_button(child));
    let (first, others) = match others.split_first() {
        Some((menu @ UiNode::Menu { .. }, rest)) => (Some(*menu), rest),
        _ => (None, &others[..]),
    };
    let mut left = 4;
    if let Some(menu) = first {
        let w = if is_wide { natural_size(menu, rect.w, theme).w + 16 } else { 26 };
        placer.place(menu, Rect::new(left, y, w, h), inside);
        left += w + 6;
    }
    for child in others.iter().rev() {
        let size = natural_size(child, rect.w / 4, theme);
        let w = match child {
            UiNode::Text { content, .. } => text_width(theme.body_font.into(), content) + 2,
            _ => size.w,
        };
        // Whatever finds no room is left out.
        if right - w < left {
            break;
        }
        right -= w;
        let child_h = size.h.min(h);
        placer.place(child, Rect::new(right, y + centered(h, child_h), w, child_h), inside);
        let next_to_icon = matches!(child, UiNode::Button { label, .. } if label.is_empty());
        right -= if next_to_icon { 0 } else { 6 };
    }
    let share = (right - 6 - left) / (windows.len() as i32).max(1) - WINDOW_GAP;
    let w = share.clamp(WINDOW_W.0, WINDOW_W.1);
    for window in windows {
        if left + w > right {
            break;
        }
        placer.place(window, Rect::new(left, y, w, h), inside);
        left += w + WINDOW_GAP;
    }
    placed.extend(placer.placed);
    placed
}

pub fn is_window_button(node: &UiNode) -> bool {
    matches!(node, UiNode::Button { id, .. } if id.starts_with("window:"))
}

fn ask_button(desktop: &Desktop, view: &ViewState) -> UiNode {
    let label = if desktop.agent.working().is_some() { "Working" } else { "Ask" };
    UiNode::Button {
        id: ASK.into(),
        label: label.into(),
        kind: ButtonKind::Normal,
        disabled: false,
        icon: Some(IconName::Agent),
        tip: format!("Talk with the agent ({})", ASK_KEY.replace(' ', "+")),
        active: view.agent_box.open,
    }
}

/// With space for the spark, and for the key while the agent has nothing to do.
fn ask_width(ask: &UiNode, is_wide: bool, theme: &Theme) -> i32 {
    let UiNode::Button { label, .. } = ask else { return 0 };
    let has_key = is_wide && label == "Ask";
    let key_w = if has_key { ask_key_width(theme) + 5 } else { 0 };
    let ends = if is_smooth(theme) { 25 } else { 24 };
    text_width(theme.control_font.into(), label) + ends + key_w
}

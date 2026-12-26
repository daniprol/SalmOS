//! The window switcher in the middle of the screen: a picture and a title for each window.

use os_core::{Desktop, IconName, UiNode};
use os_look::Theme;
use os_look::widgets::switcher_boxes;

use super::ScreenLayout;
use super::taskbar::window_of_button;
use crate::ui::rect::Rect;
use crate::ui::view_state::Switcher;

#[derive(Debug, Clone, PartialEq)]
pub struct SwitcherPart {
    pub ground: Rect,
    pub tiles: Vec<Tile>,
    pub chosen: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub rect: Rect,
    pub icon: IconName,
    pub title: String,
}

pub fn switcher(
    switcher: &Switcher,
    desktop: &Desktop,
    layout: &ScreenLayout,
    theme: &Theme,
) -> SwitcherPart {
    let Switcher { windows, chosen } = switcher;
    let (w, h) = (layout.width as f32, layout.height as f32);
    let (ground, boxes) = switcher_boxes(theme, w, h, windows.len());
    let tile = |(id, rect): (&String, os_look::Rect)| Tile {
        rect: rect.into(),
        icon: layout.icon_of(id),
        title: title_of(desktop, id),
    };
    let tiles = windows.iter().zip(boxes).map(tile).collect();
    SwitcherPart { ground: ground.into(), tiles, chosen: *chosen }
}

/// Only the taskbar knows the minimized windows.
fn title_of(desktop: &Desktop, id: &str) -> String {
    let window = desktop.windows.iter().find(|window| window.id() == Some(id));
    let button = || {
        let mut buttons = desktop.bar.iter().flat_map(UiNode::children);
        buttons.find(|button| window_of_button(button) == Some(id))
    };
    match window.or_else(button) {
        Some(UiNode::Window { title, .. } | UiNode::Button { label: title, .. }) => title.clone(),
        _ => id.into(),
    }
}

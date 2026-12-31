//! The icons on the desktop and in the dock, and what the mouse carries.

use std::borrow::Cow;

use os_core::{Desktop, UiNode};
use os_look::Theme;
use os_look::theme::Bar;
use os_look::widgets::{cargo_size, dock_boxes};

use super::place::{Inside, Placer};
use super::taskbar::is_window_button;
use super::{Parts, Placed, Surface, add_own};
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::{Cargo, Carried, ViewState};

/// From the corner of the desktop to the first icon.
const EDGE: (i32, i32) = (10, 14);
/// From the mouse to the label of what it carries.
const BESIDE_MOUSE: (i32, i32) = (14, 10);

/// What the mouse carries, above everything else.
#[derive(Debug, Clone, PartialEq)]
pub enum CarriedPart<'a> {
    Icon(Box<Placed<'a>>),
    /// The first of the rows, and how many there are.
    Rows {
        rect: Rect,
        label: String,
        count: usize,
    },
}

/// The places for icons fill the screen in columns from the top left.
pub fn icon_slots(count: usize, theme: &Theme, area: Rect) -> Vec<Rect> {
    if theme.bar_style == Bar::Dock {
        return Vec::new();
    }
    let (w, h) = theme.desk_icon_size();
    let (w, h) = (px(w), px(h));
    // A little closer together when that saves a column.
    let room = area.h - EDGE.1;
    let least = room / (count.max(1) as i32);
    let step = if least >= h - 8 { least.min(h + 4) } else { h + 4 };
    let per_column = (room / step).max(1);
    let slot = |index: i32| {
        let x = EDGE.0 + index / per_column * w;
        Rect::new(x, area.y + EDGE.1 + index % per_column * step, w, h.min(step))
    };
    (0..count as i32).map(slot).collect()
}

/// In themes with a dock the icons are there.
pub fn icons<'a>(
    icons: &'a [UiNode],
    slots: &[Rect],
    theme: &Theme,
    view: &ViewState,
    area: Rect,
) -> Vec<Placed<'a>> {
    if slots.is_empty() {
        return Vec::new();
    }
    let mut placer = Placer::new(theme, view);
    let on_desktop = Inside { window: "", clip: area, surface: Surface::Desktop };
    for (index, icon) in without_carried(icons.iter().collect(), icons, view) {
        placer.place(icon, slots[index], on_desktop);
    }
    placer.placed
}

/// The number of the place for each icon. The others make room where the carried one would go.
fn without_carried<'a>(
    shown: Vec<&'a UiNode>,
    icons: &[UiNode],
    view: &ViewState,
) -> Vec<(usize, &'a UiNode)> {
    let Some((from, to)) = carried_place(icons, view) else {
        return shown.into_iter().enumerate().collect();
    };
    let others = shown.into_iter().enumerate().filter(|(index, _)| *index != from);
    others.enumerate().map(|(at, (_, icon))| (at + usize::from(at >= to), icon)).collect()
}

/// Where the carried icon was, and where it would go.
fn carried_place(icons: &[UiNode], view: &ViewState) -> Option<(usize, usize)> {
    let Some(Carried { what: Cargo::Icon { id, to, .. }, .. }) = &view.carried else { return None };
    let from = icons.iter().position(|icon| icon.id() == Some(id))?;
    Some((from, to.unwrap_or(from)))
}

pub struct Dock<'a> {
    /// The first box is the ground. Empty in themes without a dock.
    pub placed: Vec<Placed<'a>>,
    /// The places of the icons of the desktop.
    pub slots: Vec<Rect>,
}

/// The icons of the desktop, and the windows of all other apps after them.
pub fn dock<'a>(desktop: &'a Desktop, theme: &Theme, view: &ViewState, screen: Rect) -> Dock<'a> {
    if theme.bar_style != Bar::Dock {
        return Dock { placed: Vec::new(), slots: Vec::new() };
    }
    let mut items = dock_items(desktop);
    let extra = items.split_off(desktop.icons.len());
    let count = items.len() + extra.len();
    let (ground, boxes) = dock_boxes(theme, screen.w as f32, screen.h as f32, count);
    let boxes: Vec<Rect> = boxes.into_iter().map(Rect::from).collect();
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: "", clip: screen, surface: Surface::MenuBar };
    let nothing = UiNode::Row { gives: Default::default(), gap: None, children: Vec::new() };
    placer.placed.push(add_own(&nothing, ground.into(), inside, Parts::Dock));
    let after = desktop.icons.len();
    let items = without_carried(items, &desktop.icons, view);
    for (index, item) in items.into_iter().chain((after..).zip(extra)) {
        placer.add(item, boxes[index], inside, Parts::Dock);
    }
    Dock { placed: placer.placed, slots: boxes[..after].to_vec() }
}

/// First one for each icon of the desktop. An app that runs is there with its window, so that a click
/// brings it to the front.
fn dock_items(desktop: &Desktop) -> Vec<&UiNode> {
    let windows = desktop.bar.iter().flat_map(UiNode::children).filter(|it| is_window_button(it));
    let mut windows: Vec<&UiNode> = windows.collect();
    let mut items: Vec<&UiNode> = Vec::new();
    for icon in &desktop.icons {
        let runs = windows.iter().position(|button| {
            let window = super::window_of_button(button);
            icon.id().zip(window).is_some_and(|(icon, window)| is_icon_of(icon, window))
        });
        items.push(runs.map_or(icon, |index| windows.remove(index)));
    }
    items.extend(windows);
    items
}

/// Whether a window belongs to the app of an icon, by their ids. The second window of an app has a
/// number after its name. An icon for a file belongs to no window.
pub fn is_icon_of(icon: &str, window: &str) -> bool {
    let Some(app) = icon.strip_prefix("os.open:") else { return false };
    let is_number = |it: &str| !it.is_empty() && it.bytes().all(|byte| byte.is_ascii_digit());
    let rest = window.strip_prefix(app);
    rest.is_some_and(|rest| rest.is_empty() || rest.strip_prefix('-').is_some_and(is_number))
}

/// What the mouse carries now.
pub fn carried<'a>(
    desktop: &'a Desktop,
    slots: &[Rect],
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Option<CarriedPart<'a>> {
    let Carried { at: (x, y), what } = view.carried.as_ref()?;
    match what {
        // The words about its new place say it already.
        Cargo::Rows { .. } if view.held.is_some() => None,
        Cargo::Rows { rows, label, .. } => {
            let (w, h) = cargo_size(theme, label, rows.len());
            let (w, h) = (px(w), px(h));
            let x = (x + BESIDE_MOUSE.0).min(screen.w - w - 4);
            let y = (y + BESIDE_MOUSE.1).min(screen.h - h - 4);
            let rect = Rect::new(x, y, w, h);
            Some(CarriedPart::Rows { rect, label: label.clone(), count: rows.len() })
        }
        Cargo::Icon { hold, .. } => {
            let (from, _) = carried_place(&desktop.icons, view)?;
            let slot = slots.get(from)?;
            let rect = Rect::new(x - hold.0, y - hold.1, slot.w, slot.h);
            let is_docked = theme.bar_style == Bar::Dock;
            let (node, parts) = if is_docked {
                (*dock_items(desktop).get(from)?, Parts::Dock)
            } else {
                (&desktop.icons[from], Parts::None)
            };
            let surface = if is_docked { Surface::MenuBar } else { Surface::Desktop };
            let icon = Placed {
                node: Cow::Borrowed(node),
                rect,
                clip: screen,
                window: "",
                surface,
                parts,
            };
            Some(CarriedPart::Icon(Box::new(icon)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_belongs_to_the_icon_of_its_app() {
        assert!(is_icon_of("os.open:notes", "notes"));
        assert!(is_icon_of("os.open:notes", "notes-2"));
        assert!(!is_icon_of("os.open:notes", "notes-web"));
        assert!(!is_icon_of("os.open:notes", "notes-"));
        assert!(!is_icon_of("os.open_path:notes", "notes"));
    }
}

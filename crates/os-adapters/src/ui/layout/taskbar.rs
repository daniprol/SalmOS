//! The bar at the edge of the screen: the app `os_bar`, and at its end the Ask button and the clock,
//! which are the OS's own. Some themes also have a dock, with the apps of the desktop.

use os_core::{ButtonKind, Desktop, IconName, TextStyle, UiNode, tr};
use os_look::Theme;
use os_look::theme::Bar;
use os_look::widgets::{bar_boxes, dock_box, dock_item};

use super::place::{Inside, Placer};
use super::size::natural_size;
use super::{Parts, Placed, Surface, owned};
use crate::ui::agent_box::{ASK, LEAVE_FULL_SCREEN};
use crate::ui::card::is_asked;
use crate::ui::font::text_width;
use crate::ui::mode::is_yolo;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::{DESKTOP, ViewState};

/// On a screen that is narrower than this, there is no clock and no key on the Ask button.
const NARROW: i32 = 640;
/// A window on the bar is never narrower than this. It is only a picture then.
const LEAST_TASK: i32 = 34;

/// The space for windows: everything but the bar and the dock.
pub fn work_area(theme: &Theme, w: i32, h: i32) -> Rect {
    bar_boxes(theme, w as f32, h as f32).work.into()
}

pub fn taskbar<'a>(
    desktop: &'a Desktop,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let boxes = bar_boxes(theme, screen.w as f32, screen.h as f32);
    let (rect, inner) = (Rect::from(boxes.bar), Rect::from(boxes.inner));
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
    let is_wide = screen.w >= NARROW;

    // The OS's own part comes first, so that nothing in the row can push it away.
    let mut right = inner.right();
    let mut own = |node: &UiNode, rect: Rect, parts: Parts| {
        let mut placer = Placer::new(theme, view);
        placer.add(node, rect, Inside { window: DESKTOP, ..inside }, parts);
        placed.extend(placer.placed.into_iter().map(|it| owned(it, DESKTOP)));
    };
    if is_wide && !view.clock.is_empty() {
        let clock = UiNode::text(view.clock.clone(), TextStyle::Normal);
        let w = px(theme.clock_w(&view.clock));
        right -= w;
        own(&clock, Rect::new(right, inner.y, w, inner.h), Parts::Clock);
        right -= 6;
    }
    let ask = ask_button(desktop, view);
    let key = if is_wide && label_of(&ask) == tr("Ask") { ask_key(desktop) } else { String::new() };
    let ask_w = px(theme.ask_w(label_of(&ask), &key));
    let ask_h = px(theme.ask_h(boxes.inner));
    right -= ask_w;
    own(&ask, Rect::new(right, inner.y + centered(inner.h, ask_h), ask_w, ask_h), Parts::Ask(key));
    right -= 8;
    if view.full_screen {
        let side = px(theme.bar_tool(boxes.inner));
        right -= side;
        let rect = Rect::new(right, inner.y + centered(inner.h, side), side, side);
        own(&leave_button(desktop), rect, Parts::None);
    }

    let children = desktop.bar.iter().flat_map(UiNode::children);
    let (windows, others): (Vec<_>, Vec<_>) = children.partition(|child| is_window_button(child));
    let (first, others) = match others.split_first() {
        Some((menu @ UiNode::Menu { .. }, rest)) => (Some(*menu), rest),
        _ => (None, &others[..]),
    };
    let mut left = inner.x;
    if let Some(menu) = first {
        let label = if is_wide { label_of(menu) } else { "" };
        let w = px(theme.start_w(label));
        placer.add(menu, Rect::new(left, inner.y, w, inner.h), inside, Parts::Start);
        left += w + px(theme.start_gap());
    }
    for child in others.iter().rev() {
        let is_tool = matches!(child, UiNode::Button { label, .. } if label.is_empty());
        let side = px(theme.bar_tool(boxes.inner));
        let (w, h) = match child {
            _ if is_tool => (side, side),
            UiNode::Text { content, .. } => (text_width(theme.body, content) + 1, px(theme.line_h)),
            _ => {
                let size = natural_size(child, inner.w / 4, theme);
                (size.w, size.h.min(inner.h))
            }
        };
        // Whatever finds no room is left out.
        if right - w < left {
            break;
        }
        right -= w;
        placer.place(child, Rect::new(right, inner.y + centered(inner.h, h), w, h), inside);
        right -= if is_tool { 0 } else { 8 };
    }
    let row = Rect::new(left, inner.y, right - 8 - left, inner.h);
    if theme.bar_style != Bar::Dock {
        let row = Rect::from(theme.task_box(row.into()));
        place_windows(&mut placer, &windows, row, inside);
    } else if let Some(front) = windows.iter().find(|it| is_active(it)) {
        // In themes with a dock the windows are there. Only the name of the front one is here.
        let mut name = Placer::new(theme, view);
        let node = UiNode::text(label_of(front), TextStyle::Normal);
        name.add(&node, row, inside, Parts::Front);
        placed.extend(name.placed.into_iter().map(|it| owned(it, "")));
    }
    placed.extend(placer.placed);
    placed
}

/// The windows share the row. They get narrower when there are many.
fn place_windows<'a>(
    placer: &mut Placer<'a, '_>,
    windows: &[&'a UiNode],
    row: Rect,
    inside: Inside<'a>,
) {
    let gap = px(placer.theme.task_gap());
    let share = row.w / (windows.len() as i32).max(1) - gap;
    let mut left = row.x;
    for window in windows {
        let w = px(placer.theme.task_w(label_of(window))).min(share).max(LEAST_TASK);
        if left + w > row.right() {
            break;
        }
        placer.place(window, Rect::new(left, row.y, w, row.h), inside);
        left += w + gap;
    }
}

/// The apps of the desktop, and the windows of all other apps after them. The first box is the
/// ground. Empty in themes without a dock.
pub fn dock<'a>(
    desktop: &'a Desktop,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    if theme.bar_style != Bar::Dock {
        return Vec::new();
    }
    let windows = desktop.bar.iter().flat_map(UiNode::children).filter(|it| is_window_button(it));
    let mut windows: Vec<&UiNode> = windows.collect();
    let mut items: Vec<&UiNode> = Vec::new();
    for app in &desktop.icons {
        // An app that runs is there with its window, so that a click brings it to the front.
        let runs = windows.iter().position(|window| icon_of(window) == icon_of(app));
        items.push(runs.map_or(app, |index| windows.remove(index)));
    }
    items.extend(windows);

    let ground = dock_box(screen.w as f32, screen.h as f32, items.len());
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: "", clip: screen, surface: Surface::MenuBar };
    let nothing = UiNode::Row { gap: None, children: Vec::new() };
    let mut empty = Placer::new(theme, view);
    empty.add(&nothing, ground.into(), inside, Parts::Dock);
    placer.placed.extend(empty.placed.into_iter().map(|it| owned(it, "")));
    for (index, item) in items.into_iter().enumerate() {
        placer.add(item, dock_item(ground, index).into(), inside, Parts::Dock);
    }
    placer.placed
}

fn is_active(button: &UiNode) -> bool {
    matches!(button, UiNode::Button { active: true, .. })
}

fn icon_of(node: &UiNode) -> Option<IconName> {
    match node {
        UiNode::Icon { name, .. } => Some(*name),
        UiNode::Button { icon, .. } => *icon,
        _ => None,
    }
}

pub(super) fn label_of(node: &UiNode) -> &str {
    match node {
        UiNode::Button { label, .. } | UiNode::Menu { label, .. } => label,
        _ => "",
    }
}

pub fn is_window_button(node: &UiNode) -> bool {
    window_of_button(node).is_some()
}

/// The id of the window that a button of the bar is for.
pub fn window_of_button(node: &UiNode) -> Option<&str> {
    match node {
        UiNode::Button { id, .. } => id.strip_prefix("window:"),
        _ => None,
    }
}

fn ask_button(desktop: &Desktop, view: &ViewState) -> UiNode {
    let label = match &desktop.agent {
        _ if is_asked(desktop) => tr("Question"),
        agent if agent.paused.is_some() => tr("Paused"),
        agent if agent.working().is_some() => tr("Working"),
        _ if is_yolo(desktop) => "YOLO",
        _ => tr("Ask"),
    };
    let is_loud = is_asked(desktop) || is_yolo(desktop);
    UiNode::Button {
        id: ASK.into(),
        label: label.into(),
        // The person should notice it.
        kind: if is_loud { ButtonKind::Fix } else { ButtonKind::Normal },
        disabled: false,
        icon: Some(IconName::Agent),
        tip: with_keys(tr("Talk with the agent"), "ask", desktop),
        active: view.agent_box.open,
    }
}

/// Always there in full screen, so that a person finds the way back.
fn leave_button(desktop: &Desktop) -> UiNode {
    let tip = with_keys(tr("Leave full screen"), "full_screen", desktop);
    UiNode::icon_button(LEAVE_FULL_SCREEN, IconName::Fit, &tip, true)
}

/// What a button does, and the keys that do the same.
fn with_keys(words: &str, action: &str, desktop: &Desktop) -> String {
    match desktop.shortcuts.hint(action) {
        Some(keys) => format!("{words} ({keys})"),
        None => words.into(),
    }
}

/// Such as `Ctrl K`, on the Ask button while the agent has nothing to do.
fn ask_key(desktop: &Desktop) -> String {
    desktop.shortcuts.keys_of("ask").first().map_or(String::new(), |keys| keys.caps().join(" "))
}

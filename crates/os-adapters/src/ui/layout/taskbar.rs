//! The bar at the edge of the screen: the app `os_bar`, and at its end the Ask button and the clock,
//! which are the OS's own.

use os_core::ui::WINDOW_BUTTON;
use os_core::{ButtonKind, Desktop, IconName, TextStyle, Tone, UiNode, tr};
use os_look::Theme;
use os_look::theme::Bar;
use os_look::widgets::{BarBoxes, bar_boxes};

use super::place::{Inside, Placer};
use super::size::natural_size;
use super::{Parts, Placed, Surface, add_own};
use crate::ui::agent_box::{ASK, LEAVE_FULL_SCREEN};
use crate::ui::card::is_asked;
use crate::ui::font::text_width;
use crate::ui::mode::is_yolo;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::{DESKTOP, ViewState};

/// On a screen that is narrower than this, there is no clock and no key on the Ask button.
const NARROW: i32 = 640;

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
    let is_wide = screen.w >= NARROW;
    let mut placer = Placer::new(theme, view);
    let mut placed = match &desktop.bar {
        Some(bar) => {
            placer.add(bar, rect, inside, Parts::MenuBar);
            std::mem::take(&mut placer.placed)
        }
        None => {
            let nothing =
                UiNode::Row { gives: Default::default(), gap: None, children: Vec::new() };
            vec![add_own(&nothing, rect, inside, Parts::MenuBar)]
        }
    };
    // The OS's own part comes first, so that nothing in the row can push it away.
    let own = place_own_part(desktop, theme, view, &boxes, inside, is_wide);
    placed.extend(own.placed);

    let children = desktop.bar.iter().flat_map(UiNode::children);
    let (windows, others): (Vec<_>, Vec<_>) = children.partition(|child| is_window_button(child));
    let (left, others) = place_start_and_choice(&mut placer, &others, inner, inside, is_wide);
    let tool_side = px(theme.bar_tool(boxes.inner));
    let right = place_right_items(&mut placer, others, inner, left, own.start, tool_side, inside);
    let row = Rect::new(left, inner.y, right - 8 - left, inner.h);
    if theme.bar_style != Bar::Dock {
        let row = Rect::from(theme.task_box(row.into()));
        place_windows(&mut placer, &windows, row, inside);
    } else if let Some(front) = windows.iter().find(|it| is_active(it)) {
        // In themes with a dock the windows are there. Only the name of the front one is here.
        let node = UiNode::text(label_of(front), TextStyle::Normal);
        placed.push(add_own(&node, row, inside, Parts::Front));
    }
    placed.extend(placer.placed);
    placed
}

/// The clock, the Ask button and the button that leaves full screen, from the right end of the bar.
struct OwnPart<'a> {
    placed: Vec<Placed<'a>>,
    /// Where this part starts, and so the rest of the bar ends.
    start: i32,
}

fn place_own_part<'a>(
    desktop: &Desktop,
    theme: &Theme,
    view: &ViewState,
    boxes: &BarBoxes,
    inside: Inside<'a>,
    is_wide: bool,
) -> OwnPart<'a> {
    let inner = Rect::from(boxes.inner);
    let inside = Inside { window: DESKTOP, ..inside };
    let mut placed = Vec::new();
    let mut right = inner.right();
    if is_wide && !view.clock.is_empty() {
        let clock = UiNode::text(view.clock.clone(), TextStyle::Normal);
        let w = px(theme.clock_w(&view.clock));
        right -= w;
        placed.push(add_own(&clock, Rect::new(right, inner.y, w, inner.h), inside, Parts::Clock));
        right -= 6;
    }
    let ask = ask_button(desktop, view);
    let key = if is_wide && label_of(&ask) == tr("Ask") { ask_key(desktop) } else { String::new() };
    let ask_w = px(theme.ask_w(label_of(&ask), &key));
    let ask_h = px(theme.ask_h(boxes.inner));
    right -= ask_w;
    let rect = Rect::new(right, inner.y + centered(inner.h, ask_h), ask_w, ask_h);
    placed.push(add_own(&ask, rect, inside, Parts::Ask(key)));
    right -= 8;
    if view.full_screen {
        let side = px(theme.bar_tool(boxes.inner));
        right -= side;
        let rect = Rect::new(right, inner.y + centered(inner.h, side), side, side);
        placed.push(add_own(&leave_button(desktop), rect, inside, Parts::None));
    }
    OwnPart { placed, start: right }
}

/// The menu at the start of the bar, and a choice beside it, such as that of the workspaces. Returns
/// where the rest of the bar starts, and what is left to place.
fn place_start_and_choice<'a, 'o>(
    placer: &mut Placer<'a, '_>,
    others: &'o [&'a UiNode],
    inner: Rect,
    inside: Inside<'a>,
    is_wide: bool,
) -> (i32, &'o [&'a UiNode]) {
    let theme = placer.theme;
    let mut left = inner.x;
    let others = match others.split_first() {
        Some((menu @ UiNode::Menu { .. }, rest)) => {
            let label = if is_wide { label_of(menu) } else { "" };
            let w = px(theme.start_w(label));
            placer.add(menu, Rect::new(left, inner.y, w, inner.h), inside, Parts::Start);
            left += w + px(theme.start_gap());
            rest
        }
        _ => others,
    };
    let others = match others.split_first() {
        Some((choice @ UiNode::Select { .. }, rest)) => {
            let size = natural_size(choice, inner.w / 4, theme);
            let h = size.h.min(inner.h);
            let rect = Rect::new(left, inner.y + centered(inner.h, h), size.w, h);
            placer.place(choice, rect, Inside { surface: Surface::Face, ..inside });
            left += size.w + px(theme.start_gap());
            rest
        }
        _ => others,
    };
    (left, others)
}

/// The other widgets of the bar, from the right, between `left` and `right`. Returns where the last
/// of them starts.
fn place_right_items<'a>(
    placer: &mut Placer<'a, '_>,
    others: &[&'a UiNode],
    inner: Rect,
    left: i32,
    right: i32,
    tool_side: i32,
    inside: Inside<'a>,
) -> i32 {
    let theme = placer.theme;
    let mut right = right;
    for child in others.iter().rev() {
        let is_tool = matches!(child, UiNode::Button { label, .. } if label.is_empty());
        let (w, h) = match child {
            _ if is_tool => (tool_side, tool_side),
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
    right
}

/// The windows share the row. They get narrower when there are many.
fn place_windows<'a>(
    placer: &mut Placer<'a, '_>,
    windows: &[&'a UiNode],
    row: Rect,
    inside: Inside<'a>,
) {
    let gap = px(placer.theme.task_gap());
    // Only a picture has room then.
    let least = px(placer.theme.small_icon()) + 18;
    let share = row.w / (windows.len() as i32).max(1) - gap;
    let mut left = row.x;
    for window in windows {
        let w = px(placer.theme.task_w(label_of(window))).min(share).max(least);
        if left + w > row.right() {
            break;
        }
        placer.place(window, Rect::new(left, row.y, w, row.h), inside);
        left += w + gap;
    }
}

fn is_active(button: &UiNode) -> bool {
    matches!(button, UiNode::Button { active: true, .. })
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
        UiNode::Button { id, .. } => id.strip_prefix(WINDOW_BUTTON),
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
        tone: Tone::Neutral,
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

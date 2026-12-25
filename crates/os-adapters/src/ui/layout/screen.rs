//! The layout of the whole desktop: icons, windows, the taskbar, the agent box and the permission
//! question.

use os_core::{Desktop, IconName, UiNode};
use os_look::Theme;
use os_look::theme::Bar;
use os_look::widgets::{DESK_ICON_H, DESK_ICON_W};

use super::agent_box::agent_box;
use super::content::window_height;
use super::permission::permission;
use super::place::{Inside, Placer};
use super::popup::{Popup, popup_of};
use super::shortcut_list::{ShortcutList, shortcut_list};
use super::size::natural_size;
use super::switcher::{SwitcherPart, switcher};
use super::taskbar::{dock, taskbar, work_area};
use super::tooltip::{Tooltip, tooltip_of};
use super::window::{TRIAL_H, WindowPart, split_content};
use super::{Placed, Surface};
use crate::ui::agent_box::asked_about;
use crate::ui::card::covering;
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::ViewState;

/// For a window that does not say how wide it is.
const WINDOW_W: i32 = 480;
/// Coordinates beyond this are mistakes, and would overflow.
const FAR: i32 = 20_000;

/// Every box on the screen, from back to front in the order of the fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLayout<'a> {
    pub width: i32,
    pub height: i32,
    pub icons: Vec<Placed<'a>>,
    /// One list per window. The first box is the window itself.
    pub windows: Vec<Vec<Placed<'a>>>,
    /// The agent's suggestion for the front window, at its corner.
    pub suggestion: Vec<Placed<'a>>,
    /// The taskbar. The first box is the bar itself.
    pub bar: Vec<Placed<'a>>,
    /// The apps at the bottom, in themes that have a dock. The first box is its ground.
    pub dock: Vec<Placed<'a>>,
    /// The first box is the ground of the agent box. Empty while it is closed.
    pub agent_box: Vec<Placed<'a>>,
    /// The permission question, when there is one: a window too. It blocks everything else.
    pub permission: Vec<Placed<'a>>,
    /// The icon of each window, by the id of the window.
    icon_names: Vec<(&'a str, IconName)>,
    pub popup: Option<Popup>,
    /// The window switcher. It is on top of everything, like the list of all shortcuts.
    pub switcher: Option<SwitcherPart>,
    pub shortcut_list: Option<ShortcutList>,
    pub tooltip: Option<Tooltip>,
    /// The id of the window that has the keyboard.
    pub focused: Option<&'a str>,
    /// The window that a request would be about, while the person writes one.
    pub asked_about: Option<&'a str>,
    /// The window that the agent works on.
    pub worked_on: Option<&'a str>,
}

impl<'a> ScreenLayout<'a> {
    pub fn all(&self) -> impl Iterator<Item = &Placed<'a>> {
        let windows = self.windows.iter().flatten();
        self.icons
            .iter()
            .chain(windows)
            .chain(&self.suggestion)
            .chain(&self.bar)
            .chain(&self.dock)
            .chain(&self.agent_box)
            .chain(&self.permission)
    }

    /// The icon of the app that a window belongs to.
    pub fn icon_of(&self, window: &str) -> IconName {
        let known = self.icon_names.iter().find(|(id, _)| *id == window);
        known.map_or(IconName::File, |(_, icon)| *icon)
    }

    /// Where a widget is.
    pub fn find(&self, window: &str, widget: &str) -> Option<&Placed<'a>> {
        self.all().find(|placed| placed.window == window && placed.id() == Some(widget))
    }
}

pub fn layout_desktop<'a>(
    desktop: &'a Desktop,
    theme: &Theme,
    view: &ViewState,
    width: i32,
    height: i32,
) -> ScreenLayout<'a> {
    let screen = Rect::new(0, 0, width.min(FAR), height.min(FAR));
    let area = work_area(theme, screen.w, screen.h);
    let is_trial = |node: &UiNode| desktop.trials.iter().any(|id| Some(&**id) == node.id());
    let windows = desktop.windows.iter();
    let windows = windows.map(|node| window(node, is_trial(node), theme, view, screen, area));
    let windows: Vec<_> = windows.collect();
    let question = covering(desktop);
    let is_writing = view.is_asking() && question.is_none();
    let asked_about = asked_about(desktop, view).filter(|_| is_writing);
    let mut layout = ScreenLayout {
        width: screen.w,
        height: screen.h,
        icons: icons(&desktop.icons, theme, view, area),
        suggestion: suggestion(desktop, &windows, theme, view, area),
        windows,
        bar: taskbar(desktop, theme, view, screen),
        dock: dock(desktop, theme, view, screen),
        agent_box: agent_box(desktop, theme, view, screen, area),
        permission: Vec::new(),
        icon_names: icon_names(desktop),
        popup: None,
        switcher: None,
        shortcut_list: None,
        tooltip: None,
        focused: desktop.focused.as_deref(),
        asked_about: asked_about.and_then(UiNode::id),
        worked_on: desktop.agent.working().map(|work| work.window_id.as_str()),
    };
    if let Some(question) = question {
        layout.permission = permission(question, theme, view, screen);
    } else if let Some(open) = &view.switcher {
        layout.switcher = Some(switcher(open, desktop, &layout));
    } else if view.shows_shortcuts {
        layout.shortcut_list = Some(shortcut_list(&desktop.shortcuts, theme, screen));
    } else if let Some(open) = &view.open {
        layout.popup = layout
            .find(&open.window, &open.widget)
            .and_then(|owner| popup_of(owner, view, theme, screen));
    } else if let Some(key) = &view.tip {
        let button = layout.find(&key.window, &key.widget);
        layout.tooltip = button.and_then(|button| tooltip_of(button, theme, screen));
    }
    layout
}

/// The taskbar knows the icons of the windows.
fn icon_names(desktop: &Desktop) -> Vec<(&str, IconName)> {
    let buttons = desktop.bar.iter().flat_map(UiNode::children);
    let names = buttons.filter_map(|button| match button {
        UiNode::Button { id, icon: Some(icon), .. } => Some((id.strip_prefix("window:")?, *icon)),
        _ => None,
    });
    names.collect()
}

/// Half on the frame of the front window, near its corner. While the agent box is open, it is in
/// there.
fn suggestion<'a>(
    desktop: &'a Desktop,
    windows: &[Vec<Placed<'a>>],
    theme: &Theme,
    view: &ViewState,
    area: Rect,
) -> Vec<Placed<'a>> {
    let front = desktop.focused.as_deref().filter(|_| !view.agent_box.open);
    let front = front.and_then(|id| {
        let mut both = desktop.windows.iter().zip(windows);
        both.find(|(node, _)| node.id() == Some(id))
    });
    let Some((UiNode::Window { id, children, .. }, boxes)) = front else { return Vec::new() };
    let (Some(node), Some(frame)) = (split_content(children).suggestion, boxes.first()) else {
        return Vec::new();
    };
    let size = natural_size(node, area.w, theme);
    let w = size.w.min(area.w);
    let x = (frame.rect.right() - w - 16).clamp(0, area.w - w);
    let y = (frame.rect.bottom() - size.h / 2).min(area.bottom() - size.h - 6);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: id, clip: area, surface: Surface::Face };
    placer.place(node, Rect::new(x, y, w, size.h), inside);
    placer.placed
}

/// Icons fill the screen in columns from the top left. In themes with a dock they are there.
fn icons<'a>(icons: &'a [UiNode], theme: &Theme, view: &ViewState, area: Rect) -> Vec<Placed<'a>> {
    const EDGE: (i32, i32) = (10, 14);
    if theme.bar_style == Bar::Dock {
        return Vec::new();
    }
    let mut placer = Placer::new(theme, view);
    let on_desktop = Inside { window: "", clip: area, surface: Surface::Desktop };
    let (w, h) = (px(DESK_ICON_W), px(DESK_ICON_H));
    // A little closer together when that saves a column.
    let count = icons.len().max(1) as i32;
    let room = area.h - EDGE.1;
    let step = if room / count >= h - 8 { (room / count).min(h + 4) } else { h + 4 };
    let per_column = (room / step).max(1);
    for (icon, index) in icons.iter().zip(0..) {
        let x = EDGE.0 + index / per_column * w;
        let y = area.y + EDGE.1 + index % per_column * step;
        placer.place(icon, Rect::new(x, y, w, h.min(step)), on_desktop);
    }
    placer.placed
}

fn window<'a>(
    node: &'a UiNode,
    is_trial: bool,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
    area: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Window { id, .. } = node else { return Vec::new() };
    let mut placer = Placer::new(theme, view);
    let mut part = WindowPart::new(window_rect(node, is_trial, theme, view, area), false, theme);
    if is_trial {
        part = part.with_trial_sign();
    }
    placer.place_window(node, part, Inside { window: id, clip: screen, surface: Surface::Face });
    placer.placed
}

/// Where a window is. Without a height it is as high as its content, up to the space there is.
/// The sign on a trial comes on top, so that the app has the same space as after it is installed.
fn window_rect(node: &UiNode, is_trial: bool, theme: &Theme, view: &ViewState, area: Rect) -> Rect {
    let UiNode::Window { id, x, y, w, h, .. } = node else { return Rect::default() };
    let sign_h = if is_trial { TRIAL_H } else { 0 };
    let (wanted, sign_h) = match &view.dragging {
        Some((dragged, rect)) if dragged == id => (*rect, 0),
        _ => (Rect { x: *x, y: *y, w: *w, h: *h }, sign_h),
    };
    let w = if wanted.w > 0 { wanted.w.min(FAR) } else { WINDOW_W };
    let h = if wanted.h > 0 {
        wanted.h.min(FAR)
    } else {
        window_height(node, w, theme).min((area.h - 8).max(1))
    };
    let (x, y) = (wanted.x.clamp(-FAR, FAR), wanted.y.clamp(-FAR, FAR));
    Rect::new(x, y, w, (h + sign_h).min(area.bottom() - y).max(h))
}

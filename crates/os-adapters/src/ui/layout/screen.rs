//! The layout of the whole desktop: icons, windows, the taskbar, the agent box and the permission
//! question.

use os_core::{Desktop, Theme, UiNode};

use super::agent_box::agent_box;
use super::content::window_height;
use super::permission::permission;
use super::place::{Inside, Placer};
use super::popup::{Popup, popup_of};
use super::size::natural_size;
use super::taskbar::{taskbar, work_area};
use super::tooltip::{Tooltip, tooltip_of};
use super::window::split_content;
use super::{Placed, Surface};
use crate::ui::agent_box::asked_about;
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::ViewState;

/// For a window that does not say how wide it is.
const WINDOW_W: i32 = 320;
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
    /// The first box is the ground of the agent box. Empty while it is closed.
    pub agent_box: Vec<Placed<'a>>,
    /// The permission question, when there is one: a window too. It blocks everything else.
    pub permission: Vec<Placed<'a>>,
    pub popup: Option<Popup>,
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
            .chain(&self.agent_box)
            .chain(&self.permission)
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
    let windows: Vec<_> =
        desktop.windows.iter().map(|node| window(node, theme, view, screen, area)).collect();
    let is_asked = desktop.permission.is_some();
    let asked_about = asked_about(desktop, view).filter(|_| view.is_asking() && !is_asked);
    let mut layout = ScreenLayout {
        width: screen.w,
        height: screen.h,
        icons: icons(&desktop.icons, theme, view, area),
        suggestion: suggestion(desktop, &windows, theme, view, area),
        windows,
        bar: taskbar(desktop, theme, view, screen),
        agent_box: agent_box(desktop, theme, view, screen, area),
        permission: Vec::new(),
        popup: None,
        tooltip: None,
        focused: desktop.focused.as_deref(),
        asked_about: asked_about.and_then(UiNode::id),
        worked_on: desktop.agent.working().map(|work| work.window_id.as_str()),
    };
    if let Some(question) = &desktop.permission {
        layout.permission = permission(question, theme, view, screen);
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
    let x = (frame.rect.right() - w - 10).clamp(0, area.w - w);
    let y = (frame.rect.bottom() - size.h / 2).min(area.bottom() - size.h - 3);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: id, clip: area, surface: Surface::Face };
    placer.place(node, Rect::new(x, y, w, size.h), inside);
    placer.placed
}

/// Icons fill the screen in columns from the top left.
fn icons<'a>(icons: &'a [UiNode], theme: &Theme, view: &ViewState, area: Rect) -> Vec<Placed<'a>> {
    const TOP: i32 = 12;
    const STEP: i32 = 42;
    let mut placer = Placer::new(theme, view);
    let on_desktop = Inside { window: "", clip: area, surface: Surface::Desktop };
    let sizes: Vec<_> = icons.iter().map(|icon| natural_size(icon, area.w, theme)).collect();
    // An even width, so that all icons share the same middle.
    let widest = sizes.iter().map(|size| size.w).max().unwrap_or(0).max(44);
    let column_w = (widest + 1) & !1;
    let left = (6 + centered(44, column_w)).max(1);
    let per_column = ((area.h - TOP) / STEP).max(1);
    for ((icon, size), index) in icons.iter().zip(sizes).zip(0..) {
        let x = left + index / per_column * (column_w + 6) + centered(column_w, size.w);
        let y = area.y + TOP + index % per_column * STEP;
        placer.place(icon, Rect::new(x, y, size.w, size.h), on_desktop);
    }
    placer.placed
}

fn window<'a>(
    node: &'a UiNode,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
    area: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Window { id, .. } = node else { return Vec::new() };
    let mut placer = Placer::new(theme, view);
    let rect = window_rect(node, theme, view, area);
    let inside = Inside { window: id, clip: screen, surface: Surface::Face };
    placer.place_window(node, rect, inside, false);
    placer.placed
}

/// Where a window is. Without a height it is as high as its content, up to the space there is.
fn window_rect(node: &UiNode, theme: &Theme, view: &ViewState, area: Rect) -> Rect {
    let UiNode::Window { id, x, y, w, h, .. } = node else { return Rect::default() };
    let wanted = match &view.dragging {
        Some((dragged, rect)) if dragged == id => *rect,
        _ => Rect { x: *x, y: *y, w: *w, h: *h },
    };
    let w = if wanted.w > 0 { wanted.w.min(FAR) } else { WINDOW_W };
    let h = if wanted.h > 0 {
        wanted.h.min(FAR)
    } else {
        window_height(node, w, theme).min((area.h - 4).max(1))
    };
    Rect::new(wanted.x.clamp(-FAR, FAR), wanted.y.clamp(-FAR, FAR), w, h)
}

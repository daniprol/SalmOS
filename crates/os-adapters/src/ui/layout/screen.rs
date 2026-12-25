//! The layout of the whole desktop: icons, windows, the menu bar and the permission question.

use std::borrow::Cow;

use os_core::{ButtonKind, Desktop, TextStyle, Theme, UiNode};

use super::place::{Inside, Placer};
use super::popup::{Popup, popup_of};
use super::size::{bar_height, natural_size, text_lines};
use super::text_area::editor_text_width;
use super::window::window_height;
use super::{Placed, Surface};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::{DESKTOP, ViewState};

/// For a window that does not say how wide it is.
const WINDOW_W: i32 = 320;
/// Coordinates beyond this are mistakes, and would overflow.
const FAR: i32 = 20_000;
const PERMISSION_W: i32 = 250;

/// The magic bar of the desktop: quiet at the bottom, and wide while a person writes in it.
const ASK_W: i32 = 210;
const ASK_W_OPEN: i32 = 400;

/// Every box on the screen, from back to front in the order of the fields.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLayout<'a> {
    pub width: i32,
    pub height: i32,
    /// The desktop icons, and the magic bar of the desktop while it is closed and no window is in
    /// its place.
    pub icons: Vec<Placed<'a>>,
    /// One list per window. The first box is the window itself.
    pub windows: Vec<Vec<Placed<'a>>>,
    pub bar: Vec<Placed<'a>>,
    /// The magic bar of the desktop while it is open.
    pub asking: Vec<Placed<'a>>,
    /// The permission question, when there is one: a window too. It blocks everything else.
    pub permission: Vec<Placed<'a>>,
    pub popup: Option<Popup>,
    /// The id of the window that has the keyboard.
    pub focused: Option<&'a str>,
}

impl<'a> ScreenLayout<'a> {
    pub fn all(&self) -> impl Iterator<Item = &Placed<'a>> {
        let windows = self.windows.iter().flatten();
        self.icons
            .iter()
            .chain(windows)
            .chain(&self.bar)
            .chain(&self.asking)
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
    let mut layout = ScreenLayout {
        width: screen.w,
        height: screen.h,
        icons: icons(&desktop.icons, theme, view, screen),
        windows: desktop.windows.iter().map(|node| window(node, theme, view, screen)).collect(),
        bar: Vec::new(),
        asking: Vec::new(),
        permission: Vec::new(),
        popup: None,
        focused: desktop.focused.as_deref(),
    };
    let ask = desktop_bar(desktop.busy.as_deref(), theme, view, screen);
    // While it is closed, it makes room for windows.
    let is_free = |bar: &Placed| {
        let mut frames = layout.windows.iter().filter_map(|boxes| boxes.first());
        frames.all(|frame| {
            let both = frame.rect.intersect(bar.rect);
            both.w == 0 || both.h == 0
        })
    };
    if view.is_asking() {
        layout.asking = ask;
    } else if ask.iter().all(is_free) {
        layout.icons.extend(ask);
    }
    if let Some(bar) = &desktop.bar {
        let mut placer = Placer::new(theme, view);
        let on_desktop = Inside { window: "", clip: screen, surface: Surface::Desktop };
        placer.place_menu_bar(bar, Rect::new(0, 0, screen.w, bar_height(theme) + 1), on_desktop);
        layout.bar = placer.placed;
    }
    if let Some(question) = &desktop.permission {
        layout.permission = permission(question, theme, view, screen);
    } else if let Some(open) = &view.open {
        layout.popup = layout
            .find(&open.window, &open.widget)
            .and_then(|owner| popup_of(owner, view, theme, screen));
    }
    layout
}

/// The magic bar of the desktop. `busy` is the request that the agent works on.
fn desktop_bar<'a>(
    busy: Option<&str>,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let hint = if view.is_asking() { "Ask the agent for anything" } else { "Ask the agent" };
    let node = UiNode::MagicBar {
        value: busy.unwrap_or_default().into(),
        hint: hint.into(),
        busy: busy.is_some(),
    };
    let h = natural_size(&node, screen.w, theme).h;
    let (w, h, y) = if view.is_asking() {
        (ASK_W_OPEN, h + 8, screen.h * 3 / 10)
    } else {
        (ASK_W, h, screen.h - h - 10)
    };
    let w = w.min(screen.w - 20);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: DESKTOP, clip: screen, surface: Surface::Desktop };
    placer.place(&node, Rect::new(centered(screen.w, w), y, w, h), inside);
    placer.placed.into_iter().map(|placed| owned(placed, DESKTOP)).collect()
}

/// A widget that is not in the desktop, because the OS made it for this picture.
fn owned<'a>(placed: Placed, window: &'a str) -> Placed<'a> {
    let Placed { node, rect, clip, surface, parts, .. } = placed;
    Placed { node: Cow::Owned(node.into_owned()), rect, clip, window, surface, parts }
}

/// Icons fill the screen in columns from the top left, below the menu bar.
fn icons<'a>(
    icons: &'a [UiNode],
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    const TOP: i32 = 32;
    const STEP: i32 = 42;
    let mut placer = Placer::new(theme, view);
    let on_desktop = Inside { window: "", clip: screen, surface: Surface::Desktop };
    let sizes: Vec<_> = icons.iter().map(|icon| natural_size(icon, screen.w, theme)).collect();
    // An even width, so that all icons share the same middle.
    let widest = sizes.iter().map(|size| size.w).max().unwrap_or(0).max(44);
    let column_w = (widest + 1) & !1;
    let left = (6 + centered(44, column_w)).max(1);
    let per_column = ((screen.h - TOP) / STEP).max(1);
    for ((icon, size), index) in icons.iter().zip(sizes).zip(0..) {
        let x = left + index / per_column * (column_w + 6) + centered(column_w, size.w);
        let y = TOP + index % per_column * STEP;
        placer.place(icon, Rect::new(x, y, size.w, size.h), on_desktop);
    }
    placer.placed
}

fn window<'a>(node: &'a UiNode, theme: &Theme, view: &ViewState, screen: Rect) -> Vec<Placed<'a>> {
    let UiNode::Window { id, .. } = node else { return Vec::new() };
    let mut placer = Placer::new(theme, view);
    let rect = window_rect(node, theme, view, screen);
    let inside = Inside { window: id, clip: screen, surface: Surface::Face };
    placer.place_window(node, rect, inside, false);
    placer.placed
}

/// Where a window is. Without a height it is as high as its content, up to the screen's height.
fn window_rect(node: &UiNode, theme: &Theme, view: &ViewState, screen: Rect) -> Rect {
    let UiNode::Window { id, x, y, w, h, .. } = node else { return Rect::default() };
    let wanted = match &view.dragging {
        Some((dragged, rect)) if dragged == id => *rect,
        _ => Rect { x: *x, y: *y, w: *w, h: *h },
    };
    let w = if wanted.w > 0 { wanted.w.min(FAR) } else { WINDOW_W };
    let h = if wanted.h > 0 {
        wanted.h.min(FAR)
    } else {
        window_height(node, w, theme).min((screen.h - bar_height(theme) - 4).max(1))
    };
    Rect::new(wanted.x.clamp(-FAR, FAR), wanted.y.clamp(-FAR, FAR), w, h)
}

/// The one window that an app can't draw. The separator at the top keeps the place of the
/// hazard band. The detail, for example a long command, is shown in full or scrolls. A question
/// without an id is for somebody at another computer, so it has no buttons.
fn permission<'a>(
    question: &'a UiNode,
    theme: &Theme,
    view: &ViewState,
    screen: Rect,
) -> Vec<Placed<'a>> {
    let UiNode::Permission { id, action, detail, .. } = question else { return Vec::new() };
    let w = PERMISSION_W.min(screen.w - 14);
    let inner_w = w - (i32::from(theme.border) + i32::from(theme.pad)) * 2;
    let text_w = editor_text_width(inner_w, theme);
    let detail_lines = text_lines(theme, detail, TextStyle::Normal, text_w).len();
    let button = |id: &str, label: &str, kind| UiNode::Button {
        id: id.into(),
        label: label.into(),
        kind,
        disabled: false,
    };
    let (answers, note) = if id.is_empty() {
        (None, "The person at that computer is being asked.")
    } else {
        let deny = button(DENY, "Deny", ButtonKind::Primary);
        let allow = button(ALLOW, "Allow once", ButtonKind::Normal);
        let answers = UiNode::Row { gap: None, children: vec![deny, allow] };
        (Some(answers), "Only a person can answer this.")
    };
    let mut children = vec![
        UiNode::Separator,
        UiNode::Text { content: action.clone(), style: TextStyle::Normal },
        UiNode::Input {
            id: PERMISSION_DETAIL.into(),
            value: detail.clone(),
            placeholder: String::new(),
            rows: detail_lines.min(1000) as u16,
        },
    ];
    if detail.is_empty() {
        children.pop();
    }
    children.extend(answers);
    children.push(UiNode::Text { content: note.into(), style: TextStyle::Dim });
    let node = UiNode::Window {
        id: id.clone(),
        title: "Permission needed".into(),
        x: 0,
        y: 0,
        w,
        h: 0,
        modal: true,
        children,
    };
    let h = window_height(&node, w, theme).min((screen.h - 8).max(1));
    let rect = Rect::new(centered(screen.w, w), centered(screen.h, h).max(4), w, h);
    let mut placer = Placer::new(theme, view);
    let inside = Inside { window: id, clip: screen, surface: Surface::Face };
    placer.place_window(&node, rect, inside, true);
    placer.placed.into_iter().map(|placed| owned(placed, id)).collect()
}

/// The widget ids inside the permission question. The window id is the id of the question.
pub const DENY: &str = "deny";
pub const ALLOW: &str = "allow";
pub const PERMISSION_DETAIL: &str = "detail";

//! The parts of a window: its frame, its title bar and buttons, and the space for its content.

use os_core::theme::{Frame, Glyph, TitleButtons, WindowAction};
use os_core::{Theme, UiNode};

use super::fit::{heights, total};
use super::scroll::ScrollArea;
use super::size::{bar_height, is_menu_bar, natural_size};
use crate::ui::font::{Face, shorten, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;

const GRIP: i32 = 9;

#[derive(Debug, Clone, PartialEq)]
pub struct WindowPart {
    /// The frame. In themes with a title tab, the tab is above it.
    pub body: Rect,
    pub tab: Option<Rect>,
    /// Drag here to move the window.
    pub title_bar: Rect,
    /// The title, shortened to the space there is, and its left edge and width.
    pub title: String,
    pub title_x: i32,
    pub title_w: i32,
    /// The left and right end of the space between the buttons.
    pub between_buttons: (i32, i32),
    pub buttons: Vec<TitleButton>,
    /// Drag here to change the size.
    pub grip: Rect,
    /// Set when the content is too tall for the window.
    pub scroll: Option<ScrollArea>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleButton {
    pub action: WindowAction,
    pub glyph: Glyph,
    /// What is drawn.
    pub face: Rect,
    /// What can be clicked: a little more.
    pub target: Rect,
}

impl WindowPart {
    /// `plain` windows have no buttons.
    pub fn new(rect: Rect, title: &str, plain: bool, theme: &Theme) -> Self {
        let (border, h) = (i32::from(theme.border), i32::from(theme.title.h));
        let grip = Rect::new(rect.right() - GRIP, rect.bottom() - GRIP, GRIP + 2, GRIP + 2);
        let mut part = if theme.title.tab {
            let button_count = (theme.title.left.len() + theme.title.right.len()) as i32;
            let title_w = text_width(theme.title_font.into(), title);
            let tab_w = (title_w + (h - 2) * button_count + 24).min(rect.w);
            let above = h + border;
            let body = Rect::new(rect.x, rect.y + above, rect.w, rect.h - above);
            let title_bar = Rect::new(rect.x + 2, rect.y + 2, tab_w - 4, h);
            let tab = Some(Rect::new(rect.x, rect.y, tab_w, above));
            WindowPart { tab, ..title_parts(title_bar, title, plain, body, theme) }
        } else {
            let title_bar = Rect::new(rect.x + border, rect.y + border, rect.w - border * 2, h);
            title_parts(title_bar, title, plain, rect, theme)
        };
        part.grip = grip;
        part
    }

    /// True on the visible part of the window. Beside a title tab there is nothing.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.body.contains(x, y) || self.tab.is_some_and(|tab| tab.contains(x, y))
    }
}

fn title_parts(bar: Rect, title: &str, plain: bool, body: Rect, theme: &Theme) -> WindowPart {
    let (size, margin, between) = match theme.title.buttons {
        TitleButtons::Dots => (8, 9, 5),
        // An even size puts the marks at the height of the title's letters.
        _ if is_smooth(theme) => ((bar.h - 4) & !1, 3, 2),
        _ => (bar.h - 4, 3, 2),
    };
    let button_y = bar.y + centered(bar.h, size);
    let (mut left, mut right) = (bar.x + margin, bar.right() - margin);
    let mut buttons = Vec::new();
    let mut add = |x: i32, (action, glyph): (WindowAction, Glyph)| {
        buttons.push(TitleButton {
            action,
            glyph,
            face: Rect::new(x, button_y, size, size),
            target: Rect::new(x - 1, bar.y, size + 2, bar.h),
        });
    };
    if !plain {
        for button in &theme.title.left {
            add(left, *button);
            left += size + between;
        }
        for button in theme.title.right.iter().rev() {
            right -= size;
            add(right, *button);
            right -= between;
        }
    }
    let face = Face::from(theme.title_font);
    // In line with the content below.
    let inset = if is_smooth(theme) && !theme.title.center { i32::from(theme.pad) - 3 } else { 3 };
    let title = shorten(face, title, right - left - inset - 3).into_owned();
    let title_w = text_width(face, &title);
    let mut title_x = left + inset;
    if theme.title.center {
        let middle = bar.x + centered(bar.w, title_w);
        title_x = middle.min(right - 3 - title_w).max(title_x);
    }
    WindowPart {
        body,
        tab: None,
        title_bar: bar,
        title,
        title_x,
        title_w,
        between_buttons: (left, right),
        buttons,
        grip: Rect::default(),
        scroll: None,
    }
}

/// Distance from the window's top edge to its content: the frame, the title bar, and then a
/// thin line or, below a title tab, the frame again.
pub fn content_top(theme: &Theme) -> i32 {
    let border = i32::from(theme.border);
    let below_title = match (theme.title.tab, theme.frame) {
        (true, _) => border,
        (false, Frame::Raised) => 0,
        (false, _) => 1,
    };
    border + i32::from(theme.title.h) + below_title
}

/// The menu bar at the top, the content in the middle, and the magic bar at the bottom.
pub fn split_content(children: &[UiNode]) -> (Option<&UiNode>, &[UiNode], Option<&UiNode>) {
    let (menu_bar, rest) = match children {
        [first, rest @ ..] if is_menu_bar(first) => (Some(first), rest),
        _ => (None, children),
    };
    match rest {
        [middle @ .., last @ UiNode::MagicBar { .. }] => (menu_bar, middle, Some(last)),
        _ => (menu_bar, rest, None),
    }
}

/// The height that a window needs to show all of its content.
pub fn window_height(window: &UiNode, width: i32, theme: &Theme) -> i32 {
    let UiNode::Window { children, .. } = window else { return 0 };
    let (menu_bar, content, magic_bar) = split_content(children);
    let (border, pad) = (i32::from(theme.border), i32::from(theme.pad));
    let menu_h = if menu_bar.is_some() { bar_height(theme) } else { 0 };
    let magic_h = magic_bar.map_or(0, |bar| natural_size(bar, width, theme).h);
    let content_h =
        total(&heights(content, width - (border + pad) * 2, theme), i32::from(theme.gap));
    content_top(theme) + menu_h + pad + content_h + pad + magic_h + border
}

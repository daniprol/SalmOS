//! How large a widget wants to be, before it gets a place.

use std::ops::Range;

use os_core::theme::Primary;
use os_core::{ButtonKind, TextStyle, Theme, UiNode};

use super::content::window_height;
use super::fit::{heights, row_sizes, split_widths, total};
use super::flow::flow;
use super::grid::grid_cell;
use super::preview::preview_size;
use super::slider::SLIDER_H;
use crate::ui::font::{Face, text_width, wrap};
use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;

/// Pictures and gaps larger than this are mistakes.
const MAX_PICTURE: u32 = 4096;
const MAX_GAP: u16 = 256;
/// Buttons with a picture instead of a label.
const ICON_BUTTON_W: i32 = 20;
/// Beside the label of a button without a frame.
pub const PLAIN_MARGIN: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

/// True for a `Row` that starts with a `Menu`.
pub fn is_menu_bar(node: &UiNode) -> bool {
    matches!(node, UiNode::Row { children, .. }
        if matches!(children.first(), Some(UiNode::Menu { .. })))
}

/// True for widgets that take the full width. The others keep their natural width.
pub fn is_wide(node: &UiNode) -> bool {
    match node {
        UiNode::Row { children, .. } | UiNode::Column { children, .. } => {
            is_menu_bar(node) || children.iter().any(is_wide)
        }
        UiNode::Link { .. }
        | UiNode::Button { .. }
        | UiNode::Checkbox { .. }
        | UiNode::Radio { .. }
        | UiNode::Select { .. }
        | UiNode::Menu { .. }
        | UiNode::Icon { .. }
        | UiNode::BitmapBox { .. }
        | UiNode::Preview { .. }
        | UiNode::Permission { .. } => false,
        _ => true,
    }
}

/// True for widgets that use up spare height, or give some up when space is short.
pub fn is_tall(node: &UiNode) -> bool {
    match node {
        UiNode::List { .. }
        | UiNode::Table { .. }
        | UiNode::Scroll { .. }
        | UiNode::SplitPane { .. }
        | UiNode::Terminal { .. } => true,
        UiNode::Input { rows, .. } => *rows > 1,
        UiNode::Row { children, .. }
        | UiNode::Column { children, .. }
        | UiNode::Tabs { children, .. } => children.iter().any(is_tall),
        // A keypad grows with its window. Pictures keep their size.
        UiNode::Grid { children, .. } => {
            children.iter().any(|child| is_tall(child) || matches!(child, UiNode::Button { .. }))
        }
        _ => false,
    }
}

pub fn tab_height(theme: &Theme) -> i32 {
    i32::from(theme.row_h) + 5
}

pub fn bar_height(theme: &Theme) -> i32 {
    i32::from(theme.row_h) + 4
}

/// The height of one row in a list or table. Never 0, so that it can divide.
pub fn row_height(theme: &Theme) -> i32 {
    i32::from(theme.row_h).max(1)
}

/// The height of one line of text. Never 0 either.
pub fn line_height(theme: &Theme) -> i32 {
    i32::from(theme.line_h).max(1)
}

pub fn gap_or_default(gap: Option<u16>, theme: &Theme) -> i32 {
    gap.map_or(i32::from(theme.gap), |gap| i32::from(gap.min(MAX_GAP)))
}

/// The font of a text style, and how many times larger it is drawn.
pub fn text_look(theme: &Theme, style: TextStyle) -> (Face, i32) {
    match (style, is_smooth(theme)) {
        (TextStyle::Heading, false) => (Face::Strong, 2),
        (TextStyle::Heading, true) => (Face::SansBold, 2),
        (TextStyle::Mono, false) => (Face::Mono, 1),
        (TextStyle::Mono, true) => (Face::SansMono, 1),
        _ => (theme.body_font.into(), 1),
    }
}

/// The font on keys, such as `Tab` on a suggestion.
pub fn key_face(theme: &Theme) -> Face {
    if is_smooth(theme) { Face::SansBold } else { Face::Thin }
}

/// The width of the `Tab` key on a suggestion.
pub fn tab_key_width(theme: &Theme) -> i32 {
    text_width(key_face(theme), "Tab") + if is_smooth(theme) { 3 } else { 2 }
}

/// Where the content of a `Group` starts. Smooth themes have the label above the frame.
pub fn group_top(theme: &Theme) -> i32 {
    12 + if is_smooth(theme) { i32::from(theme.pad) + 2 } else { 0 }
}

/// The page below the tabs. Smooth themes have no frame around it.
pub fn tab_page(tabs: Rect, theme: &Theme) -> Rect {
    let (tab_h, pad) = (tab_height(theme), i32::from(theme.pad));
    let Rect { x, y, w, h } = tabs;
    if is_smooth(theme) {
        Rect::new(x, y + tab_h + pad, w, h - tab_h - pad)
    } else {
        Rect::new(x, y + tab_h, w, h - tab_h).inset(pad)
    }
}

/// The width of a page when the tabs have `width`, and the height that is not for the page.
pub fn tab_page_space(width: i32, theme: &Theme) -> (i32, i32) {
    let page = tab_page(Rect::new(0, 0, width, 0), theme);
    (page.w, page.y + if is_smooth(theme) { 0 } else { i32::from(theme.pad) })
}

pub fn text_lines(theme: &Theme, content: &str, style: TextStyle, width: i32) -> Vec<Range<usize>> {
    let (face, scale) = text_look(theme, style);
    let margin = if style == TextStyle::Error { 8 } else { 0 };
    wrap(face, content, (width - margin) / scale)
}

fn widest(face: Face, texts: &[String]) -> i32 {
    texts.iter().map(|text| text_width(face, text)).max().unwrap_or(0)
}

/// The size of a widget when `width` pixels are available.
pub fn natural_size(node: &UiNode, width: i32, theme: &Theme) -> Size {
    let face = Face::from(theme.control_font);
    let control_h = i32::from(theme.control_h);
    let pad = i32::from(theme.pad);
    let (row_h, line_h) = (row_height(theme), line_height(theme));
    let full_width = |h| Size { w: width, h };
    let stacked = |children, width| total(&heights(children, width, theme), i32::from(theme.gap));
    match node {
        UiNode::Text { content, style, .. } => {
            let (_, scale) = text_look(theme, *style);
            let lines = text_lines(theme, content, *style, width).len() as i32;
            // Without the space below the last line.
            full_width(lines * line_h * scale - (scale + 1) - (line_h - 11))
        }
        UiNode::Flow { children } => full_width(flow(children, width, theme).height),
        UiNode::Link { .. } => {
            let flowed = flow(std::slice::from_ref(node), width, theme);
            Size { w: flowed.width, h: flowed.height }
        }
        UiNode::Button { label, icon: Some(_), .. } if label.is_empty() => {
            Size { w: ICON_BUTTON_W, h: control_h }
        }
        UiNode::Button { label, kind, .. } => {
            let label_w = text_width(face, label);
            match kind {
                ButtonKind::Plain => Size { w: label_w + PLAIN_MARGIN * 2, h: control_h },
                ButtonKind::Fix => Size { w: label_w + 11, h: 13 },
                ButtonKind::Ghost => Size { w: label_w + 18 + tab_key_width(theme), h: control_h },
                _ => {
                    let has_ring = *kind == ButtonKind::Primary && theme.primary == Primary::Ring;
                    let ring = if has_ring { 6 } else { 0 };
                    Size { w: (label_w + 18).max(38) + ring, h: control_h + ring }
                }
            }
        }
        UiNode::Input { rows, style, .. } if *rows > 1 => {
            full_width(i32::from(*rows) * line_h * text_look(theme, *style).1 + 7)
        }
        // Room for the larger letters.
        UiNode::Input { style: TextStyle::Heading, .. } => full_width(control_h.max(22)),
        UiNode::Input { .. } => full_width(control_h),
        UiNode::Checkbox { label, .. } => Size { w: 17 + text_width(face, label), h: 12 },
        UiNode::Radio { options, .. } => {
            Size { w: 17 + widest(face, options), h: (options.len() as i32 * 14 - 2).max(0) }
        }
        UiNode::List { items, .. } => full_width(items.len() as i32 * row_h + 4),
        UiNode::Table { rows, .. } => full_width((rows.len() as i32 + 1) * row_h + 7),
        UiNode::Slider { .. } => full_width(SLIDER_H),
        UiNode::Progress { .. } => full_width(12),
        UiNode::BitmapBox { w, h, .. } => {
            Size { w: (*w).min(MAX_PICTURE) as i32 + 4, h: (*h).min(MAX_PICTURE) as i32 + 4 }
        }
        UiNode::Menu { label, .. } => {
            Size { w: text_width(face, label) + 12, h: bar_height(theme) }
        }
        UiNode::Select { options, .. } => {
            Size { w: widest(face, options) + control_h + 12, h: control_h }
        }
        UiNode::Tabs { children, .. } => {
            let (page_w, around) = tab_page_space(width, theme);
            full_width(around + stacked(children, page_w))
        }
        UiNode::Group { children, .. } => {
            full_width(group_top(theme) + stacked(children, width - pad * 2) + pad + 1)
        }
        UiNode::Scroll { .. } => full_width(48),
        UiNode::Icon { label, .. } => {
            Size { w: (text_width(theme.body_font.into(), label) + 6).max(34), h: 29 }
        }
        UiNode::Window { h, .. } => {
            full_width(if *h > 0 { *h } else { window_height(node, width, theme) })
        }
        UiNode::Separator => full_width(3),
        UiNode::Terminal { .. } => full_width(48),
        UiNode::Preview { label, .. } => preview_size(label, theme),
        UiNode::Grid { cols, gap, children } => {
            let gap = gap_or_default(*gap, theme);
            let (cell_w, cell_h) = grid_cell(children, *cols, width, gap, theme);
            let rows = children.len().div_ceil(usize::from(*cols).max(1));
            Size {
                w: cell_w * i32::from(*cols) + gap * (i32::from(*cols) - 1).max(0),
                h: total(&vec![cell_h; rows], gap),
            }
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w) = split_widths(width, *ratio, theme);
            let left_h = natural_size(left, left_w, theme).h;
            full_width(left_h.max(natural_size(right, right_w, theme).h))
        }
        UiNode::Column { gap, children } => {
            let sizes = children.iter().map(|child| natural_size(child, width, theme));
            let (widths, heights): (Vec<_>, Vec<_>) = sizes.map(|size| (size.w, size.h)).unzip();
            let w = if is_wide(node) { width } else { widths.into_iter().max().unwrap_or(0) };
            Size { w, h: total(&heights, gap_or_default(*gap, theme)) }
        }
        UiNode::Row { gap, children } => {
            let gap = gap_or_default(*gap, theme);
            let sizes = row_sizes(children, width, gap, theme);
            let widths: Vec<_> = sizes.iter().map(|size| size.w).collect();
            let w = if is_wide(node) { width } else { total(&widths, gap) };
            Size { w, h: sizes.iter().map(|size| size.h).max().unwrap_or(0) }
        }
        UiNode::Permission { .. } => Size { w: 0, h: 0 },
    }
}

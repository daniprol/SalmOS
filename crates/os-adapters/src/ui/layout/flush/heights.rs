//! How high the parts of such a window are, and how much space is around them.

use os_core::{ButtonKind, TextStyle, UiNode};
use os_look::Theme;

use crate::ui::layout::Strip;
use crate::ui::layout::fit::fitted;
use crate::ui::layout::rows::page_rows_height;
use crate::ui::layout::size::{
    PLAIN_MARGIN, error_padding, gap_or_default, is_tall, line_height, natural_size, text_lines,
};
use crate::ui::layout::text_area::Lettering;
use crate::ui::rect::px;

/// A list beside something else is at the side, and only a person or an app with a reason makes it wider than
/// this.
const SIDE_W: f32 = 220.0;
/// What stands beside a table is left out in a window that is narrower than this.
const ROOM_FOR_TWO: i32 = 560;
/// The least height of a list, a log or an editor.
const LEAST: i32 = 72;
/// Between the edge and a text.
pub fn page_margin(theme: &Theme) -> i32 {
    px(theme.page_pad())
}

/// Above the first line of an editor and of a scrolling page.
pub fn page_top(theme: &Theme) -> i32 {
    px(theme.page_pad() * 0.8)
}

/// Buttons without a frame have their own space around the picture or the label.
pub fn edge_of(node: Option<&UiNode>, is_tools: bool, theme: &Theme) -> i32 {
    match node {
        _ if is_tools => px(theme.toolbar_pad()),
        Some(UiNode::Button { kind: ButtonKind::Plain, .. }) => page_margin(theme) - PLAIN_MARGIN,
        _ => page_margin(theme),
    }
}

/// What each child of a window or a column is.
pub fn strips(children: &[UiNode], is_window: bool) -> Vec<Option<Strip>> {
    let last = children.len().saturating_sub(1);
    let strip = |(index, node): (usize, &UiNode)| match node {
        UiNode::Row { .. } if index == 0 && is_window => Some(Strip::Tools),
        UiNode::Text { .. } if index == last && index > 0 && is_window => Some(Strip::Status),
        _ => None,
    };
    children.iter().enumerate().map(strip).collect()
}

/// The widths of the two sides of a `SplitPane`, and whether the left one is a list that leads to
/// what is on the right. The right one is 0 when there is no room for it. `limit` keeps such a list narrow.
pub fn sides(
    (width, ratio): (i32, f32),
    limit: bool,
    left: &UiNode,
    theme: &Theme,
) -> (i32, i32, bool) {
    let has = |wanted: fn(&UiNode) -> bool| wanted(left) || left.children().into_iter().any(wanted);
    if width < ROOM_FOR_TWO && has(|node| matches!(node, UiNode::Table { .. })) {
        return (width, 0, false);
    }
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.5 };
    let left_w = px(width as f32 * ratio);
    let is_side = has(|node| matches!(node, UiNode::List { .. } | UiNode::Steps { .. }));
    let left_w = if is_side && limit { left_w.min(px(theme.text_size(SIDE_W))) } else { left_w };
    (left_w, (width - left_w).max(0), is_side)
}

/// The height that a widget wants in a window from edge to edge.
pub fn page_natural_height(node: &UiNode, width: i32, at_side: bool, theme: &Theme) -> i32 {
    let margin = page_margin(theme);
    let text_w = width - margin * 2;
    match node {
        UiNode::Row { .. } => natural_size(node, text_w, theme).h + px(theme.gap),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            let heights = children.iter().map(|it| page_natural_height(it, width, at_side, theme));
            heights.sum::<i32>() + gaps
        }
        UiNode::SplitPane { id, ratio, left, right } => {
            let (left_w, right_w, is_side) = sides((width, *ratio), id.is_empty(), left, theme);
            let left_h = page_natural_height(left, left_w, is_side, theme);
            left_h.max(page_natural_height(right, right_w, false, theme))
        }
        UiNode::Separator => 1,
        UiNode::List { .. } | UiNode::Table { .. } | UiNode::Steps { .. } => {
            page_rows_height(node, at_side, theme)
        }
        UiNode::Input { plain: true, rows, style, .. } if *rows > 1 => {
            page_look(theme, *style).height(i32::from(*rows))
        }
        UiNode::Input { plain: true, style, .. } => title_height(theme, *style),
        UiNode::Text { style, content, .. } => {
            let lines = text_lines(theme, content, *style, text_w).len() as i32;
            let inside = lines * line_height(theme, *style) + error_padding(*style).1 * 2;
            above_text(theme, *style) + inside + px(theme.gap / 2.0)
        }
        UiNode::Scroll { .. }
        | UiNode::Terminal { .. }
        | UiNode::ChatLog { .. }
        | UiNode::Feed { .. }
        | UiNode::Document { .. } => natural_size(node, width, theme).h,
        _ => natural_size(node, text_w, theme).h + px(theme.gap),
    }
}

/// Above a text among other things. A heading is the title of its page.
pub fn above_text(theme: &Theme, style: TextStyle) -> i32 {
    if style == TextStyle::Heading { page_top(theme) } else { px(theme.gap / 2.0) }
}

/// An input for the title of a page, with some space above it.
fn title_height(theme: &Theme, style: TextStyle) -> i32 {
    page_top(theme) + line_height(theme, style)
}

pub fn page_look(theme: &Theme, style: TextStyle) -> Lettering {
    Lettering::plain(theme, style, (page_margin(theme), px(theme.gap / 2.0)))
}

/// The natural heights of the parts of a window.
pub fn page_natural_heights(children: &[UiNode], width: i32, theme: &Theme) -> Vec<i32> {
    let strips = strips(children, true);
    let heights = children.iter().enumerate().map(|(index, child)| match strips[index] {
        Some(strip) => strip_height(strip, theme),
        None => {
            page_natural_height(child, width, false, theme)
                + above_first(child, index, &strips, theme)
        }
    });
    heights.collect()
}

/// The extra space above a window's content when it starts with a control, such as a field.
pub fn above_first(node: &UiNode, index: usize, strips: &[Option<Strip>], theme: &Theme) -> i32 {
    let is_first = strips[..index].iter().all(Option::is_some);
    match node {
        UiNode::Input { plain: false, .. } | UiNode::Button { .. } | UiNode::Grid { .. }
            if is_first =>
        {
            page_top(theme) - px(theme.gap / 2.0)
        }
        _ => 0,
    }
}

fn strip_height(strip: Strip, theme: &Theme) -> i32 {
    match strip {
        Strip::Tools => px(theme.toolbar_h),
        Strip::Status => px(theme.status_h()),
    }
}

/// The height that is left of a widget when space is short.
pub fn page_least_height(node: &UiNode, width: i32, theme: &Theme) -> i32 {
    match node {
        _ if !is_tall(node) => page_natural_height(node, width, false, theme),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            children.iter().map(|child| page_least_height(child, width, theme)).sum::<i32>() + gaps
        }
        UiNode::SplitPane { id, ratio, left, right } => {
            let (left_w, right_w, _) = sides((width, *ratio), id.is_empty(), left, theme);
            page_least_height(left, left_w, theme).max(page_least_height(right, right_w, theme))
        }
        _ => page_natural_height(node, width, false, theme).min(LEAST),
    }
}

/// Nothing is between the widgets, unless the app says so.
pub fn column_gap(gap: Option<u16>, theme: &Theme) -> i32 {
    gap.map_or(0, |gap| gap_or_default(Some(gap), theme))
}

/// The heights of the parts of a window in a space of `available` pixels.
pub fn page_heights(children: &[UiNode], width: i32, available: i32, theme: &Theme) -> Vec<i32> {
    let heights = page_natural_heights(children, width, theme);
    fitted(children, heights, available, 0, |child| page_least_height(child, width, theme))
}

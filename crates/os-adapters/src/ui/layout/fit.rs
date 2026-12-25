//! How widgets share the space that they have: heights in a stack and widths in a row.

use os_core::{Theme, UiNode};

use super::size::{Size, gap_or_default, is_tall, is_wide, natural_size, tab_page_space};
use crate::ui::themes::is_smooth;

/// A list, a log or an editor is never less high than this, or it would be of no use. When there
/// is not even that much space, the window scrolls. One with little content needs less.
const MIN_TALL: i32 = 36;
const MIN_TALL_SHORT: i32 = 20;
/// Buttons and checkboxes in a crowded row get narrower, down to this.
const MIN_LABEL: i32 = 38;
/// The least width for a widget that takes the space the others leave.
const MIN_WIDE: i32 = 24;
/// The lengths of things in a line, with a gap between them.
pub fn total(lengths: &[i32], gap: i32) -> i32 {
    lengths.iter().sum::<i32>() + gap * (lengths.len() as i32 - 1).max(0)
}

/// The natural heights of stacked widgets.
pub fn heights(children: &[UiNode], width: i32, theme: &Theme) -> Vec<i32> {
    children.iter().map(|child| natural_size(child, width, theme).h).collect()
}

/// The height that a widget needs when everything in it that can give up height has done so.
pub fn least_height(node: &UiNode, width: i32, theme: &Theme) -> i32 {
    let stacked = |children: &[UiNode], width, gap| {
        let heights: Vec<_> =
            children.iter().map(|child| least_height(child, width, theme)).collect();
        total(&heights, gap)
    };
    match node {
        _ if !is_tall(node) => natural_size(node, width, theme).h,
        UiNode::Column { gap, children } => stacked(children, width, gap_or_default(*gap, theme)),
        UiNode::Tabs { children, .. } => {
            let (page_w, around) = tab_page_space(width, theme);
            around + stacked(children, page_w, i32::from(theme.gap))
        }
        UiNode::Row { gap, children } => {
            let sizes = row_sizes(children, width, gap_or_default(*gap, theme), theme);
            let least =
                children.iter().zip(sizes).map(|(child, size)| least_height(child, size.w, theme));
            least.max().unwrap_or(0)
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w) = split_widths(width, *ratio, theme);
            least_height(left, left_w, theme).max(least_height(right, right_w, theme))
        }
        // Keys that are cut are of no use.
        UiNode::Grid { .. } => natural_size(node, width, theme).h,
        _ => natural_size(node, width, theme).h.clamp(MIN_TALL_SHORT, MIN_TALL),
    }
}

/// The heights of stacked widgets in a space of `available` pixels: tall widgets share what is
/// left over, or give it up when space is short.
pub fn fitted_heights(
    children: &[UiNode],
    width: i32,
    available: i32,
    gap: i32,
    theme: &Theme,
) -> Vec<i32> {
    let natural = heights(children, width, theme);
    fitted(children, natural, available, gap, |child| least_height(child, width, theme))
}

/// Shares the space that is left among the tall widgets. `least` tells how much of its natural
/// height each one keeps.
pub fn fitted(
    children: &[UiNode],
    mut heights: Vec<i32>,
    available: i32,
    gap: i32,
    least: impl Fn(&UiNode) -> i32,
) -> Vec<i32> {
    let tall = children.iter().filter(|child| is_tall(child)).count() as i32;
    if tall > 0 {
        let extra = (available - total(&heights, gap)) / tall;
        for (height, child) in heights.iter_mut().zip(children).filter(|(_, child)| is_tall(child))
        {
            *height = (*height + extra).max(least(child));
        }
    }
    heights
}

/// The sizes of the widgets in a row. Narrow ones keep their natural width, wide ones share
/// what is left. In a crowded row, long labels are cut.
pub fn row_sizes(children: &[UiNode], width: i32, gap: i32, theme: &Theme) -> Vec<Size> {
    let mut narrow: Vec<Option<Size>> = children
        .iter()
        .map(|child| (!is_wide(child)).then(|| natural_size(child, width, theme)))
        .collect();
    let widths_of = |sizes: &[Option<Size>]| -> Vec<i32> {
        sizes.iter().map(|size| size.map_or(0, |size| size.w)).collect()
    };
    let wide = narrow.iter().filter(|size| size.is_none()).count() as i32;
    let missing = total(&widths_of(&narrow), gap) + wide * MIN_WIDE - width;
    cut_labels(children, &mut narrow, missing);
    let widths = widths_of(&narrow);
    let share = ((width - total(&widths, gap)) / wide.max(1)).max(MIN_WIDE);
    let wide_size = |child| Size { w: share, ..natural_size(child, share, theme) };
    children
        .iter()
        .zip(narrow)
        .map(|(child, size)| size.unwrap_or_else(|| wide_size(child)))
        .collect()
}

/// Makes buttons and checkboxes narrower until `missing` pixels are found, the widest first.
fn cut_labels(children: &[UiNode], sizes: &mut [Option<Size>], mut missing: i32) {
    if missing <= 0 {
        return;
    }
    let has_label = |node: &UiNode| matches!(node, UiNode::Button { .. } | UiNode::Checkbox { .. });
    let labeled = children.iter().zip(sizes).filter(|(child, _)| has_label(child));
    let mut labeled: Vec<_> = labeled.filter_map(|(_, size)| size.as_mut()).collect();
    labeled.sort_by_key(|size| -size.w);
    for size in labeled {
        let cut = missing.min(size.w - MIN_LABEL).max(0);
        size.w -= cut;
        missing -= cut;
    }
}

/// The space between the two sides of a `SplitPane`, with a line in its middle.
pub fn split_gap(theme: &Theme) -> i32 {
    if is_smooth(theme) { i32::from(theme.gap) * 2 + 1 } else { 5 }
}

/// The widths of the two sides of a `SplitPane`.
pub fn split_widths(width: i32, ratio: f32, theme: &Theme) -> (i32, i32) {
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.5 };
    let room = (width - split_gap(theme)).max(0);
    let left = (room as f32 * ratio).round() as i32;
    (left, room - left)
}

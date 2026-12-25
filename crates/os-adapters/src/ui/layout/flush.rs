//! Windows from edge to edge: toolbars, lists and pages without a box around them and without
//! space between them. They keep only the distance to the edge that text needs.

use os_core::{ButtonKind, Theme, UiNode};

use super::fit::fitted;
use super::place::{Inside, Placer};
use super::rows::{ROWS_MARGIN, header_height, list_page, page_row_height, table_page};
use super::size::{
    PLAIN_MARGIN, gap_or_default, is_tall, is_wide, line_height, natural_size, text_look,
};
use super::text_area::{Lettering, TextArea};
use super::{Parts, Surface};
use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;

/// A list beside something else is a sidebar, and never gets wider than this.
const SIDEBAR: i32 = 130;
/// What stands beside a table is left out in a window that is narrower than this.
const ROOM_FOR_TWO: i32 = 420;
/// The least height of a list, a log or an editor.
const LEAST: i32 = 36;
/// Above the first line of an editor and of a scrolling page.
pub const PAGE_TOP: i32 = 6;
/// The space for a title, with 6 pixels above it.
const TITLE_H: i32 = 26;
/// Above and below a line of text.
const LINE_ABOVE: i32 = 4;

/// Between the edge and a text.
pub fn text_margin(theme: &Theme) -> i32 {
    if is_smooth(theme) { 12 } else { 8 }
}

/// The height of a toolbar with one row of buttons.
fn toolbar_height(theme: &Theme) -> i32 {
    if is_smooth(theme) { 26 } else { 22 }
}

/// Buttons without a frame have their own space around the picture or the label.
fn edge_of(node: Option<&UiNode>, theme: &Theme) -> i32 {
    match node {
        Some(UiNode::Button { label, icon: Some(_), .. }) if label.is_empty() => 6,
        Some(UiNode::Button { kind: ButtonKind::Plain, .. }) => text_margin(theme) - PLAIN_MARGIN,
        _ => text_margin(theme),
    }
}

/// The widths of the two sides of a `SplitPane`, with a line of one pixel between them. The right
/// one is 0 when there is no room for it.
fn sides(width: i32, ratio: f32, left: &UiNode, theme: &Theme) -> (i32, i32) {
    let has = |wanted: fn(&UiNode) -> bool| wanted(left) || left.children().into_iter().any(wanted);
    if width < ROOM_FOR_TWO && has(|node| matches!(node, UiNode::Table { .. })) {
        return (width, 0);
    }
    let (left_w, _) = super::fit::split_widths(width, ratio, theme);
    let is_sidebar = has(|node| matches!(node, UiNode::List { .. }));
    let left_w = if is_sidebar { left_w.min(SIDEBAR) } else { left_w };
    (left_w, (width - left_w - 1).max(0))
}

/// The height that a widget wants in a window from edge to edge.
pub fn natural_height(node: &UiNode, width: i32, theme: &Theme) -> i32 {
    let text_w = width - text_margin(theme) * 2;
    match node {
        UiNode::Row { .. } => toolbar_height(theme).max(natural_size(node, text_w, theme).h + 6),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            children.iter().map(|child| natural_height(child, width, theme)).sum::<i32>() + gaps
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w) = sides(width, *ratio, left, theme);
            natural_height(left, left_w, theme).max(natural_height(right, right_w, theme))
        }
        UiNode::Separator => 1,
        UiNode::List { items, .. } => items.len() as i32 * page_row_height(theme) + ROWS_MARGIN * 2,
        UiNode::Table { rows, icons, .. } => {
            let header_h = header_height(!icons.is_empty(), theme);
            header_h + rows.len() as i32 * page_row_height(theme) + ROWS_MARGIN * 2
        }
        UiNode::Input { plain: true, rows: 0..=1, .. } => TITLE_H,
        UiNode::Input { plain: true, rows, style, .. } => {
            let line_h = line_height(theme) * text_look(theme, *style).1;
            i32::from(*rows) * line_h + PAGE_TOP + PAGE_TOP / 2
        }
        UiNode::Text { .. } => natural_size(node, text_w, theme).h + LINE_ABOVE * 2,
        UiNode::Scroll { .. } | UiNode::Terminal { .. } => natural_size(node, width, theme).h,
        _ => natural_size(node, text_w, theme).h + i32::from(theme.pad),
    }
}

/// The height that is left of a widget when space is short.
pub fn least_height(node: &UiNode, width: i32, theme: &Theme) -> i32 {
    match node {
        _ if !is_tall(node) => natural_height(node, width, theme),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            children.iter().map(|child| least_height(child, width, theme)).sum::<i32>() + gaps
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w) = sides(width, *ratio, left, theme);
            least_height(left, left_w, theme).max(least_height(right, right_w, theme))
        }
        _ => natural_height(node, width, theme).min(LEAST),
    }
}

/// Nothing is between the widgets, unless the app says so.
fn column_gap(gap: Option<u16>, theme: &Theme) -> i32 {
    gap.map_or(0, |gap| gap_or_default(Some(gap), theme))
}

/// The heights of stacked widgets in a space of `available` pixels.
pub fn page_heights(
    children: &[UiNode],
    width: i32,
    available: i32,
    gap: i32,
    theme: &Theme,
) -> Vec<i32> {
    let heights = children.iter().map(|child| natural_height(child, width, theme)).collect();
    fitted(children, heights, available, gap, |child| least_height(child, width, theme))
}

impl<'a> Placer<'a, '_> {
    /// Places a widget that touches the edges of its window.
    pub fn place_on_page(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let Rect { x, y, w, h } = rect;
        let margin = text_margin(theme);
        let on_page = Inside { surface: Surface::Page, ..inside };
        match node {
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                let gap = column_gap(*gap, theme);
                let mut top = y;
                for (child, h) in children.iter().zip(page_heights(children, w, h, gap, theme)) {
                    self.place_on_page(child, Rect::new(x, top, w, h), inside);
                    top += h + gap;
                }
            }
            UiNode::SplitPane { ratio, left, right } => {
                let (left_w, right_w) = sides(w, *ratio, left, theme);
                let divider = Rect::new(x + left_w, y, 1, h);
                let has_two = right_w > 0;
                let parts = if has_two { Parts::Divider(divider) } else { Parts::None };
                self.add(node, rect, inside, parts);
                self.place_on_page(left, Rect::new(x, y, left_w, h), inside);
                if has_two {
                    self.place_on_page(right, Rect::new(x + left_w + 1, y, right_w, h), inside);
                }
            }
            UiNode::Row { children, .. } => {
                let left = edge_of(children.first(), theme);
                let right = edge_of(children.last(), theme);
                self.place(node, Rect::new(x + left, y, w - left - right, h), inside);
            }
            // Its line is one pixel below its top.
            UiNode::Separator => self.place(node, Rect::new(x, y - 1, w, 3), inside),
            UiNode::List { id, items, .. } => {
                let offset = self.view.scroll_offset(inside.window, id);
                let part = list_page(rect, items.len(), offset, theme);
                self.add(node, rect, on_page, Parts::Rows(part));
            }
            UiNode::Table { id, .. } => {
                let offset = self.view.scroll_offset(inside.window, id);
                let part = table_page(rect, node, offset, theme);
                self.add(node, rect, on_page, Parts::Rows(part));
            }
            UiNode::Input { id, value, rows, plain: true, style, .. } => {
                let view = self.view;
                let caret = view.is_focused(inside.window, id).then_some(view.caret);
                let look = Lettering::plain(theme, *style, (margin, PAGE_TOP));
                let area = if *rows > 1 {
                    let offset = view.scroll_offset(inside.window, id);
                    TextArea::with_lines(value, rect, offset, caret, look, theme)
                } else {
                    let line = Rect::new(x, y + 6, w - margin, h - 6);
                    TextArea::with_one_line(value, rect, line, caret, look)
                };
                self.add(node, rect, on_page, Parts::TextArea(area));
            }
            UiNode::Text { .. } => {
                let lines =
                    Rect::new(x + margin, y + LINE_ABOVE, w - margin * 2, h - LINE_ABOVE * 2);
                self.place(node, lines, inside);
            }
            UiNode::Scroll { id, follow, children } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                self.place_scroll(node, children, rect, on_page, offset);
            }
            UiNode::Terminal { .. } => self.place(node, rect, inside),
            _ => {
                let above = i32::from(theme.pad) / 2;
                let room = w - margin * 2;
                let w = if is_wide(node) { room } else { natural_size(node, room, theme).w };
                let h = h - i32::from(theme.pad);
                self.place(node, Rect::new(x + margin, y + above, w.min(room), h), inside);
            }
        }
    }
}

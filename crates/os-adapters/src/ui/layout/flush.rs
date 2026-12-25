//! Windows from edge to edge. The first `Row` is the toolbar, a `Text` at the end says how things
//! are, and between them are lists and pages without a box around them.

use os_core::{ButtonKind, TextStyle, UiNode};
use os_look::Theme;

use super::fit::{fitted, row_sizes};
use super::place::{Inside, Placer};
use super::rows::{page_rows_height, rows_on_page};
use super::size::{
    PLAIN_MARGIN, gap_or_default, is_tall, is_wide, line_height, natural_size, text_lines,
};
use super::text_area::{Lettering, TextArea};
use super::{Parts, Strip, Surface};
use crate::ui::rect::{Rect, centered, px};

/// A list beside something else is at the side, and never gets wider than this.
const SIDE_W: i32 = 220;
/// What stands beside a table is left out in a window that is narrower than this.
const ROOM_FOR_TWO: i32 = 560;
/// The least height of a list, a log or an editor.
const LEAST: i32 = 72;
/// The space between the buttons of a toolbar.
const TOOL_GAP: i32 = 2;

/// The space beside a text or a field in a toolbar.
const BESIDE_TOOLS: i32 = 6;

/// Between the edge and a text.
pub fn text_margin(theme: &Theme) -> i32 {
    px(theme.page_pad())
}

/// Above the first line of an editor and of a scrolling page.
pub fn page_top(theme: &Theme) -> i32 {
    px(theme.page_pad() * 0.8)
}

/// Buttons without a frame have their own space around the picture or the label.
fn edge_of(node: Option<&UiNode>, is_tools: bool, theme: &Theme) -> i32 {
    match node {
        _ if is_tools => px(theme.toolbar_pad()),
        Some(UiNode::Button { kind: ButtonKind::Plain, .. }) => text_margin(theme) - PLAIN_MARGIN,
        _ => text_margin(theme),
    }
}

/// What each child of a window or a column is.
fn strips(children: &[UiNode], is_window: bool) -> Vec<Option<Strip>> {
    let last = children.len().saturating_sub(1);
    let strip = |(index, node): (usize, &UiNode)| match node {
        UiNode::Row { .. } if index == 0 && is_window => Some(Strip::Tools),
        UiNode::Text { .. } if index == last && index > 0 && is_window => Some(Strip::Status),
        _ => None,
    };
    children.iter().enumerate().map(strip).collect()
}

/// The widths of the two sides of a `SplitPane`, and whether the left one is a list that leads to
/// what is on the right. The right one is 0 when there is no room for it.
fn sides(width: i32, ratio: f32, left: &UiNode) -> (i32, i32, bool) {
    let has = |wanted: fn(&UiNode) -> bool| wanted(left) || left.children().into_iter().any(wanted);
    if width < ROOM_FOR_TWO && has(|node| matches!(node, UiNode::Table { .. })) {
        return (width, 0, false);
    }
    let ratio = if ratio.is_finite() { ratio.clamp(0.0, 1.0) } else { 0.5 };
    let left_w = px(width as f32 * ratio);
    let is_side = has(|node| matches!(node, UiNode::List { .. }));
    let left_w = if is_side { left_w.min(SIDE_W) } else { left_w };
    (left_w, (width - left_w).max(0), is_side)
}

/// The height that a widget wants in a window from edge to edge.
fn natural_height(node: &UiNode, width: i32, at_side: bool, theme: &Theme) -> i32 {
    let margin = text_margin(theme);
    let text_w = width - margin * 2;
    match node {
        UiNode::Row { .. } => natural_size(node, text_w, theme).h + px(theme.gap),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            let heights = children.iter().map(|it| natural_height(it, width, at_side, theme));
            heights.sum::<i32>() + gaps
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w, is_side) = sides(width, *ratio, left);
            let left_h = natural_height(left, left_w, is_side, theme);
            left_h.max(natural_height(right, right_w, false, theme))
        }
        UiNode::Separator => 1,
        UiNode::List { .. } | UiNode::Table { .. } => page_rows_height(node, at_side, theme),
        UiNode::Input { plain: true, rows, style, .. } if *rows > 1 => {
            page_look(theme, *style).height(i32::from(*rows))
        }
        UiNode::Input { plain: true, style, .. } => title_height(theme, *style),
        UiNode::Text { style, content, .. } => {
            let lines = text_lines(theme, content, *style, text_w).len() as i32;
            lines * line_height(theme, *style) + above_text(theme, *style) + px(theme.gap / 2.0)
        }
        UiNode::Scroll { .. } | UiNode::Terminal { .. } => natural_size(node, width, theme).h,
        _ => natural_size(node, text_w, theme).h + px(theme.gap),
    }
}

/// Above a text among other things. A heading is the title of its page.
fn above_text(theme: &Theme, style: TextStyle) -> i32 {
    if style == TextStyle::Heading { page_top(theme) } else { px(theme.gap / 2.0) }
}

/// An input for the title of a page, with some space above it.
fn title_height(theme: &Theme, style: TextStyle) -> i32 {
    page_top(theme) + line_height(theme, style)
}

fn page_look(theme: &Theme, style: TextStyle) -> Lettering {
    Lettering::plain(theme, style, (text_margin(theme), px(theme.gap / 2.0)))
}

/// The natural heights of the parts of a window.
pub fn natural_heights(children: &[UiNode], width: i32, theme: &Theme) -> Vec<i32> {
    let heights = children.iter().zip(strips(children, true)).map(|(child, strip)| match strip {
        Some(strip) => strip_height(strip, theme),
        None => natural_height(child, width, false, theme),
    });
    let mut heights: Vec<i32> = heights.collect();
    if let Some(first) = heights.first_mut() {
        *first += above_control(children, theme);
    }
    heights
}

/// The extra space above a window's content when it starts with a control, such as a field.
fn above_control(children: &[UiNode], theme: &Theme) -> i32 {
    match children.first() {
        Some(UiNode::Input { plain: false, .. } | UiNode::Button { .. } | UiNode::Grid { .. }) => {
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
pub fn least_height(node: &UiNode, width: i32, theme: &Theme) -> i32 {
    match node {
        _ if !is_tall(node) => natural_height(node, width, false, theme),
        UiNode::Column { gap, children } => {
            let gaps = (children.len() as i32 - 1).max(0) * column_gap(*gap, theme);
            children.iter().map(|child| least_height(child, width, theme)).sum::<i32>() + gaps
        }
        UiNode::SplitPane { ratio, left, right } => {
            let (left_w, right_w, _) = sides(width, *ratio, left);
            least_height(left, left_w, theme).max(least_height(right, right_w, theme))
        }
        _ => natural_height(node, width, false, theme).min(LEAST),
    }
}

/// Nothing is between the widgets, unless the app says so.
fn column_gap(gap: Option<u16>, theme: &Theme) -> i32 {
    gap.map_or(0, |gap| gap_or_default(Some(gap), theme))
}

/// The heights of the parts of a window in a space of `available` pixels.
pub fn page_heights(children: &[UiNode], width: i32, available: i32, theme: &Theme) -> Vec<i32> {
    let heights = natural_heights(children, width, theme);
    fitted(children, heights, available, 0, |child| least_height(child, width, theme))
}

impl<'a> Placer<'a, '_> {
    /// Places the parts of a window from top to bottom.
    pub fn place_pages(
        &mut self,
        window: &'a UiNode,
        children: &'a [UiNode],
        heights: &[i32],
        column: Rect,
        inside: Inside<'a>,
    ) {
        let mut rect = column;
        let is_paper = |(child, strip): (&UiNode, Option<Strip>)| {
            strip.is_none() && !matches!(child, UiNode::SplitPane { .. })
        };
        let papers = children.iter().zip(strips(children, true)).map(is_paper);
        let mut paper: Option<Rect> = None;
        let mut top = column.y;
        for (is_paper, h) in papers.zip(heights) {
            let part = Rect::new(column.x, top, column.w, *h);
            if is_paper {
                paper = Some(paper.map_or(part, |paper| paper.union(part)));
            }
            top += h;
        }
        if let Some(paper) = paper {
            self.add(window, paper, inside, Parts::Page);
        }
        let mut above = above_control(children, self.theme);
        for ((child, strip), h) in children.iter().zip(strips(children, true)).zip(heights) {
            rect.y += above;
            rect.h = *h - std::mem::take(&mut above);
            match strip {
                Some(Strip::Tools) => self.place_tools(child, rect, inside),
                Some(Strip::Status) => {
                    self.add(child, rect, inside, Parts::Strip(Strip::Status));
                }
                None => self.place_on_page(child, rect, inside),
            }
            rect.y += rect.h;
        }
    }

    /// The buttons at the top of a window.
    fn place_tools(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let UiNode::Row { gap, children } = node else { return };
        self.add(node, rect, inside, Parts::Strip(Strip::Tools));
        let left = edge_of(children.first(), true, self.theme);
        let room = Rect::new(rect.x + left, rect.y, rect.w - left * 2, rect.h - 1);
        let gap = gap.map_or(TOOL_GAP, i32::from);
        let inside = Inside { surface: Surface::Tools, ..inside };
        // Buttons are close together. Words and fields keep away from them.
        let sizes = row_sizes(children, room.w, gap, self.theme);
        let mut x = room.x;
        for (index, (child, size)) in children.iter().zip(sizes).enumerate() {
            let is_wide = is_wide(child);
            let before = if is_wide && index > 0 { BESIDE_TOOLS } else { 0 };
            let after = if is_wide && index + 1 < children.len() { BESIDE_TOOLS } else { 0 };
            let (h, w) = (size.h.min(room.h), size.w - before - after);
            let rect = Rect::new(x + before, room.y + centered(room.h, h), w, h);
            self.place(child, rect, inside);
            x += size.w + gap;
        }
    }

    /// Places a widget that touches the edges of its window.
    fn place_on_page(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let Rect { x, y, w, h } = rect;
        let margin = text_margin(theme);
        let at_side = inside.surface == Surface::Side;
        let on_page =
            Inside { surface: if at_side { Surface::Side } else { Surface::Page }, ..inside };
        match node {
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                let gap = column_gap(*gap, theme);
                let natural = children.iter().map(|it| natural_height(it, w, at_side, theme));
                let heights =
                    fitted(children, natural.collect(), h, gap, |it| least_height(it, w, theme));
                let mut top = y;
                for (child, h) in children.iter().zip(heights) {
                    self.place_on_page(child, Rect::new(x, top, w, h), inside);
                    top += h + gap;
                }
            }
            UiNode::SplitPane { ratio, left, right } => {
                let (left_w, right_w, is_side) = sides(w, *ratio, left);
                let left_rect = Rect::new(x, y, left_w, h);
                let line = Rect::new(x + left_w - 1, y, 1, h);
                let parts = if is_side { Parts::Side(left_rect) } else { Parts::Divider(line) };
                self.add(node, rect, inside, if right_w > 0 { parts } else { Parts::None });
                let surface = if is_side { Surface::Side } else { inside.surface };
                let within = |rect: Rect, surface| Inside {
                    clip: rect.intersect(inside.clip),
                    surface,
                    ..inside
                };
                if !is_side {
                    self.add(node, left_rect, inside, Parts::Page);
                }
                self.place_on_page(left, left_rect, within(left_rect, surface));
                if right_w > 0 {
                    let right_rect = Rect::new(x + left_w, y, right_w, h);
                    self.add(node, right_rect, inside, Parts::Page);
                    self.place_on_page(right, right_rect, within(right_rect, Surface::Page));
                }
            }
            UiNode::Row { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                let left = edge_of(children.first(), false, theme);
                let right = edge_of(children.last(), false, theme);
                let room = Rect::new(x + left, y, w - left - right, h);
                self.place_row(children, room, gap_or_default(*gap, theme), inside);
            }
            UiNode::Separator => self.add(node, rect, inside, Parts::None),
            UiNode::List { id, .. } | UiNode::Table { id, .. } => {
                let offset = self.view.scroll_offset(inside.window, id);
                let part = rows_on_page(rect, node, offset, at_side, theme);
                self.add(node, rect, on_page, Parts::Rows(part));
            }
            UiNode::Input { id, value, rows, plain: true, style, .. } => {
                let view = self.view;
                let caret = view.is_focused(inside.window, id).then_some(view.caret);
                let look = page_look(theme, *style);
                let area = if *rows > 1 {
                    let offset = view.scroll_offset(inside.window, id);
                    TextArea::with_lines(value, rect, offset, caret, look, theme)
                } else {
                    let top = page_top(theme);
                    let line = Rect::new(x, y + top, w - margin, h - top);
                    TextArea::with_one_line(value, rect, line, caret, look)
                };
                self.add(node, rect, on_page, Parts::TextArea(area));
            }
            UiNode::Text { style, .. } => {
                let above = above_text(theme, *style);
                let margin = if at_side { px(theme.rows_room(true).side) + 10 } else { margin };
                let lines = Rect::new(x + margin, y + above, w - margin * 2, h - above);
                self.place(node, lines, on_page);
            }
            UiNode::Scroll { id, follow, children } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                self.place_scroll(node, children, rect, on_page, offset);
            }
            UiNode::Terminal { .. } => self.place(node, rect, inside),
            _ => {
                let above = px(theme.gap / 2.0);
                let room = w - margin * 2;
                let w = if is_wide(node) { room } else { natural_size(node, room, theme).w };
                let h = h - px(theme.gap);
                self.place(node, Rect::new(x + margin, y + above, w.min(room), h), on_page);
            }
        }
    }
}

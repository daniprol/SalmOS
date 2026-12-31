//! Windows from edge to edge. The first `Row` is the toolbar, a `Text` at the end says how things
//! are, and between them are lists and pages without a box around them.

use std::ops::Range;

use os_core::{PictureFit, TextStyle, UiNode};
use os_look::Theme;

use super::document::DocumentPart;
use super::feed::FeedPart;
use super::fit::{fitted, row_sizes};
use super::place::{Inside, Placer};
use super::rows::rows_on_page;
use super::size::{Size, gap_or_default, is_wide, line_height, natural_size, text_font};
use super::text_area::TextArea;
use super::{Parts, Strip, Surface};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use heights::{
    above_first, above_text, column_gap, edge_of, page_look, page_natural_height, sides, strips,
};

pub use heights::{page_heights, page_least_height, page_margin, page_natural_heights, page_top};

mod heights;

/// A name in front of other words, such as `#salmos` and what it is about, needs only its own width. The
/// words after it get the rest.
fn give_rest_of_name(children: &[UiNode], sizes: &mut [Size], theme: &Theme) {
    let [UiNode::Text { content, style: TextStyle::Strong, .. }, words, ..] = children else {
        return;
    };
    if let ([name, after, ..], UiNode::Text { .. }) = (sizes, words) {
        let needed = text_width(text_font(theme, TextStyle::Strong), content) + BESIDE_TOOLS * 2;
        let rest = (name.w - needed).max(0);
        (name.w, after.w) = (name.w - rest, after.w + rest);
    }
}

/// The words of a toolbar have one line, and are cut where it ends.
fn one_line(node: &UiNode, theme: &Theme) -> Option<(i32, Range<usize>)> {
    let UiNode::Text { content, style, .. } = node else { return None };
    let h = line_height(theme, *style) + super::size::error_padding(*style).1 * 2;
    Some((h, 0..content.find('\n').unwrap_or(content.len())))
}

/// The space between the buttons of a toolbar.
const TOOL_GAP: i32 = 2;

/// The space beside a text or a field in a toolbar.
const BESIDE_TOOLS: i32 = 6;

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
        let strips = strips(children, true);
        let mut rect = column;
        let is_paper = |(child, strip): (&UiNode, Option<Strip>)| {
            strip.is_none() && !matches!(child, UiNode::SplitPane { .. })
        };
        let papers = children.iter().zip(strips.iter().copied()).map(is_paper);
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
        for (index, (child, h)) in children.iter().zip(heights).enumerate() {
            let above = match strips[index] {
                None => above_first(child, index, &strips, self.theme),
                Some(_) => 0,
            };
            rect.y += above;
            rect.h = *h - above;
            match strips[index] {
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
        let UiNode::Row { gap, children, .. } = node else { return };
        self.add(node, rect, inside, Parts::Strip(Strip::Tools));
        let left = edge_of(children.first(), true, self.theme);
        let room = Rect::new(rect.x + left, rect.y, rect.w - left * 2, rect.h - 1);
        let gap = gap.map_or(TOOL_GAP, |gap| gap_or_default(Some(gap), self.theme));
        let inside = Inside { surface: Surface::Tools, ..inside };
        // Buttons are close together. Words and fields keep away from them.
        let mut sizes = row_sizes(children, room.w, gap, self.theme);
        give_rest_of_name(children, &mut sizes, self.theme);
        let mut x = room.x;
        for (index, (child, size)) in children.iter().zip(sizes).enumerate() {
            let is_wide = is_wide(child);
            let before = if is_wide && index > 0 { BESIDE_TOOLS } else { 0 };
            let is_last = index + 1 == children.len();
            let is_field = matches!(child, UiNode::Input { .. });
            let one_line = one_line(child, self.theme);
            let after = if is_wide && !(is_last && is_field) { BESIDE_TOOLS } else { 0 };
            let natural_h = one_line.as_ref().map_or(size.h, |(h, _)| *h);
            let (h, w) = (natural_h.min(room.h), size.w - before - after);
            let rect = Rect::new(x + before, room.y + centered(room.h, h), w, h);
            match one_line {
                Some((_, line)) => self.add(child, rect, inside, Parts::Lines(vec![line])),
                None => self.place(child, rect, inside),
            }
            x += size.w + gap;
        }
    }

    /// Places a widget that touches the edges of its window.
    fn place_on_page(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let Rect { x, y, w, h } = rect;
        let margin = page_margin(theme);
        let at_side = inside.surface == Surface::Side;
        let on_page =
            Inside { surface: if at_side { Surface::Side } else { Surface::Page }, ..inside };
        match node {
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                let gap = column_gap(*gap, theme);
                let natural = children.iter().map(|it| page_natural_height(it, w, at_side, theme));
                let heights = fitted(children, natural.collect(), h, gap, |it| {
                    page_least_height(it, w, theme)
                });
                let mut top = y;
                for (child, h) in children.iter().zip(heights) {
                    self.place_on_page(child, Rect::new(x, top, w, h), inside);
                    top += h + gap;
                }
            }
            UiNode::SplitPane { ratio, left, right, .. } => {
                let share = self.share_of(node, inside.window);
                let limit = !share.is_chosen;
                let (left_w, right_w, is_side) = sides((w, share.share), limit, left, theme);
                let left_rect = Rect::new(x, y, left_w, h);
                let line = Rect::new(x + left_w - 1, y, 1, h);
                let mut part = share.part(*ratio, line, (left_w, w), theme);
                part.side = is_side.then_some(left_rect);
                let parts = if right_w > 0 { Parts::Split(part) } else { Parts::None };
                self.add(node, rect, inside, parts);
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
            UiNode::Row { gap, children, .. } => {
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
            UiNode::Steps { id, follow, .. } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                let part = rows_on_page(rect, node, offset, at_side, theme);
                self.add(node, rect, on_page, Parts::Rows(part));
            }
            UiNode::Feed { id, .. } => {
                let place = self.view.feed_place(inside.window, id);
                let part = FeedPart::new(rect, node, place, true, theme);
                self.add(node, rect, on_page, Parts::Feed(part));
            }
            UiNode::Document { id, .. } => {
                let state = self.view.document_state(inside.window, id);
                let part = DocumentPart::new(rect, node, state, true, theme);
                self.add(node, rect, on_page, Parts::Document(part));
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
                // An error has a box, with the same space below it.
                let below = if *style == TextStyle::Error { px(theme.gap / 2.0) } else { 0 };
                let lines = Rect::new(x + margin, y + above, w - margin * 2, h - above - below);
                self.place(node, lines, on_page);
            }
            UiNode::Scroll { id, follow, children } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                self.place_scroll(node, children, rect, on_page, offset);
            }
            UiNode::Terminal { .. } | UiNode::ChatLog { .. } => self.place(node, rect, inside),
            // The page has margins of its own.
            UiNode::BitmapBox { fit: PictureFit::Page, id, .. } if !id.is_empty() => {
                self.place(node, rect, on_page);
            }
            UiNode::BitmapBox { fit: PictureFit::Page, .. } => {
                self.add(node, rect, inside, Parts::Around);
                self.place(node, rect.inset(margin), on_page);
            }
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

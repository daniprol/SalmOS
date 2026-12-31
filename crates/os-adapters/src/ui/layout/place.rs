//! Gives every widget its box, from the outside in.

use std::borrow::Cow;

use os_core::{PictureFit, UiNode};
use os_look::Theme;

use super::diff::DiffPart;
use super::document::DocumentPart;
use super::feed::FeedPart;
use super::fit::{fitted_heights, heights, row_sizes, split_gap, split_widths, total};
use super::flow::{Fragment, flow, is_words};
use super::flush::{page_margin, page_top};
use super::rows::{list_edge, radio_boxes, rows_in_box};
use super::scroll::ScrollArea;
use super::size::{
    chart_of, gap_or_default, group_inside, is_menu_bar, is_tall, is_wide, line_height,
    natural_size, tab_parts, text_lines,
};
use super::slider::{SliderPart, SliderRange};
use super::split::shared_room;
use super::text_area::{Lettering, TextArea};
use super::window::WindowPart;
use super::{Parts, Placed, Surface};
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::{SCROLL_END, ViewState, WidgetKey};

/// What the widgets inside a container have in common.
#[derive(Clone, Copy)]
pub struct Inside<'a> {
    pub window: &'a str,
    pub clip: Rect,
    pub surface: Surface,
}

pub struct Placer<'a, 'v> {
    pub theme: &'v Theme,
    pub view: &'v ViewState,
    /// Parents come before their children, so drawing in this order is right.
    pub placed: Vec<Placed<'a>>,
    /// How many `SplitPane`s have a place already.
    pub panes: usize,
}

impl<'a, 'v> Placer<'a, 'v> {
    pub fn new(theme: &'v Theme, view: &'v ViewState) -> Self {
        Placer { theme, view, placed: Vec::new(), panes: 0 }
    }

    pub fn add(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>, parts: Parts) {
        let Inside { window, clip, surface } = inside;
        self.placed.push(Placed { node: Cow::Borrowed(node), rect, clip, window, surface, parts });
    }

    /// Places a widget and everything in it.
    pub fn place(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let Rect { x, y, w, h } = rect;
        match node {
            UiNode::Window { .. } => {
                self.place_window(node, WindowPart::new(rect, true, theme), inside)
            }
            UiNode::Row { .. } if is_menu_bar(node) => self.place_menu_bar(node, rect, inside),
            UiNode::Row { gap, children, .. } => {
                self.add(node, rect, inside, Parts::None);
                let gap = gap_or_default(*gap, theme);
                self.place_row(children, rect, gap, inside);
            }
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                self.place_column(children, rect, gap_or_default(*gap, theme), inside);
            }
            UiNode::Grid { .. } => {
                self.add(node, rect, inside, Parts::None);
                self.place_cells(node, rect, inside);
            }
            UiNode::Flow { children } => {
                self.add(node, rect, inside, Parts::None);
                for (child, pieces) in children.iter().zip(flow(children, w, theme).pieces) {
                    self.place_in_flow(child, pieces, rect, inside);
                }
            }
            UiNode::SplitPane { ratio, left, right, .. } => {
                let share = self.share_of(node, inside.window);
                let (left_w, right_w) = split_widths(w, share.share, theme);
                let gap = split_gap(theme);
                let line = Rect::new(x + left_w + gap / 2, y, 1, h);
                let part = share.part(*ratio, line, (left_w, shared_room(w, theme)), theme);
                self.add(node, rect, inside, Parts::Split(part));
                self.place(left, Rect::new(x, y, left_w, h), inside);
                self.place(right, Rect::new(x + left_w + gap, y, right_w, h), inside);
            }
            UiNode::Tabs { labels, closable, children, .. } => {
                let (labels, page) = tab_parts(rect, labels, *closable, theme);
                self.add(node, rect, inside, Parts::Tabs(labels));
                let on_page = Inside { surface: Surface::Face, ..inside };
                self.place_column(children, page, px(theme.gap), on_page);
            }
            UiNode::Group { label, children } => {
                self.add(node, rect, inside, Parts::None);
                let room = group_inside(rect, label, theme);
                self.place_column(children, room, px(theme.gap), inside);
            }
            UiNode::Scroll { id, follow, children } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                self.place_scroll(node, children, rect, inside, offset);
            }
            UiNode::Terminal { .. } => self.place_terminal(node, rect, inside),
            UiNode::ChatLog { .. } => self.place_chat_log(node, rect, inside),
            UiNode::Preview { .. } => {
                // A cell of a grid can be wider than the picture.
                let shown_w = w.min(natural_size(node, w, theme).w);
                let rect = Rect { x: x + centered(w, shown_w), w: shown_w, ..rect };
                self.add(node, rect, inside, Parts::None);
            }
            UiNode::Link { .. } => {
                let pieces = flow(std::slice::from_ref(node), w, theme).pieces;
                pieces.into_iter().for_each(|it| self.place_in_flow(node, it, rect, inside));
            }
            _ => {
                let parts = self.leaf_parts(node, rect, inside.window);
                self.add(node, rect, inside, parts);
            }
        }
    }

    /// Places widgets next to each other, in the middle of the row's height.
    pub fn place_row(&mut self, children: &'a [UiNode], row: Rect, gap: i32, inside: Inside<'a>) {
        let mut x = row.x;
        for (child, size) in children.iter().zip(row_sizes(children, row.w, gap, self.theme)) {
            let h = if is_tall(child) { row.h } else { size.h };
            // Columns start at the top, so that a table made of them has straight lines.
            let is_column = matches!(child, UiNode::Column { .. });
            let y = if is_column { row.y } else { row.y + centered(row.h, h) };
            self.place(child, Rect::new(x, y, size.w, h), inside);
            x += size.w + gap;
        }
    }

    /// Places one widget of a `Flow`. Its `pieces` count from the corner of `flow`.
    fn place_in_flow(
        &mut self,
        node: &'a UiNode,
        mut pieces: Vec<Fragment>,
        flow: Rect,
        inside: Inside<'a>,
    ) {
        for piece in &mut pieces {
            piece.rect.x += flow.x;
            piece.rect.y += flow.y;
        }
        let Some(rect) = pieces.iter().map(|piece| piece.rect).reduce(Rect::union) else { return };
        if is_words(node) {
            self.add(node, rect, inside, Parts::Fragments(pieces));
        } else {
            self.place(node, rect, inside);
        }
    }

    /// How far a `Scroll` is moved. One that follows its content starts at the end.
    pub fn scroll_start(&self, window: &str, id: &str, follow: bool) -> i32 {
        let start = if follow { SCROLL_END } else { 0 };
        self.view.scroll.get(&WidgetKey::new(window, id)).copied().unwrap_or(start)
    }

    /// The clickable and measured parts of a widget without children.
    fn leaf_parts(&self, node: &UiNode, rect: Rect, window: &str) -> Parts {
        let (theme, view) = (self.theme, self.view);
        match node {
            UiNode::Text { content, style, .. } => {
                Parts::Lines(text_lines(theme, content, *style, rect.w))
            }
            UiNode::List { id, .. } | UiNode::Table { id, .. } => {
                Parts::Rows(rows_in_box(rect, node, view.scroll_offset(window, id), theme))
            }
            UiNode::Steps { id, follow, .. } => {
                Parts::Rows(rows_in_box(rect, node, self.scroll_start(window, id, *follow), theme))
            }
            UiNode::Feed { id, .. } => {
                Parts::Feed(FeedPart::new(rect, node, view.feed_place(window, id), false, theme))
            }
            UiNode::Document { id, .. } => {
                let state = view.document_state(window, id);
                Parts::Document(DocumentPart::new(rect, node, state, false, theme))
            }
            UiNode::Radio { options, .. } => {
                Parts::Options(radio_boxes(rect, options.len(), theme))
            }
            UiNode::Input { id, value, rows, plain, style, .. } => {
                let caret = view.is_focused(window, id).then_some(view.caret);
                let look = Lettering::of_input(theme, *style, *plain);
                Parts::TextArea(if *rows > 1 {
                    let offset = view.scroll_offset(window, id);
                    TextArea::with_lines(value, rect, offset, caret, look, theme)
                } else {
                    let shown = rect.inset(look.edge);
                    TextArea::with_one_line(value, rect, shown, caret, look)
                })
            }
            UiNode::Chart { .. } => match chart_of(node, theme) {
                Some(chart) => Parts::Chart(chart.plot(theme, rect.into()).into()),
                None => Parts::None,
            },
            UiNode::Diff { lines } => Parts::Diff(DiffPart::new(lines, rect.w, theme)),
            UiNode::Slider { id, value, min, max, step } => {
                let range = SliderRange { min: *min, max: *max, step: *step };
                let sliding = view.sliding.as_ref().filter(|(key, _)| key.is(window, id));
                Parts::Slider(SliderPart::new(
                    rect,
                    sliding.map_or(*value, |it| it.1),
                    range,
                    self.theme,
                ))
            }
            _ => Parts::None,
        }
    }

    /// The menu bar of a window: menus from the left and texts from the right.
    pub fn place_menu_bar(&mut self, bar: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        self.add(bar, rect, inside, Parts::MenuBar);
        let on_bar = Inside { surface: Surface::Tools, ..inside };
        // Every menu has space before its label, which then lines up with what is below.
        let pad = px(self.theme.pad);
        let (mut left, mut right) = (rect.x + (pad - 10).max(2), rect.right() - pad);
        for child in bar.children() {
            if let UiNode::Text { content, style, .. } = child {
                let text_w = text_width(self.theme.body, content) + 1;
                right -= text_w;
                let h = line_height(self.theme, *style);
                self.place(
                    child,
                    Rect::new(right, rect.y + centered(rect.h, h), text_w, h),
                    on_bar,
                );
                right -= 16;
            } else {
                let size = natural_size(child, rect.w, self.theme);
                // Menus touch each other. Anything else was put there by an app or an agent.
                let is_menu = matches!(child, UiNode::Menu { .. });
                let (w, h, gap) = if is_menu {
                    (size.w, rect.h, 0)
                } else {
                    (size.w.min(rect.w / 4), size.h.min(rect.h - 3), px(self.theme.gap))
                };
                let y = rect.y + centered(rect.h, h);
                self.place(child, Rect::new(left, y, w, h), on_bar);
                left += w + gap;
            }
        }
    }

    fn place_column(&mut self, children: &'a [UiNode], rect: Rect, gap: i32, inside: Inside<'a>) {
        let heights = fitted_heights(children, rect.w, rect.h, gap, self.theme);
        self.stack(children, &heights, rect, gap, inside);
    }

    pub fn stack(
        &mut self,
        children: &'a [UiNode],
        heights: &[i32],
        rect: Rect,
        gap: i32,
        inside: Inside<'a>,
    ) {
        let mut y = rect.y;
        for (child, &h) in children.iter().zip(heights) {
            let natural_w =
                if is_wide(child) { rect.w } else { natural_size(child, rect.w, self.theme).w };
            self.place(child, Rect::new(rect.x, y, natural_w.min(rect.w), h), inside);
            y += h + gap;
        }
    }

    /// On the page of a window it has no box, and the bar is there only when it is needed.
    pub fn place_scroll(
        &mut self,
        node: &'a UiNode,
        children: &'a [UiNode],
        rect: Rect,
        inside: Inside<'a>,
        offset: i32,
    ) {
        let theme = self.theme;
        let gap = px(theme.gap);
        let on_page = inside.surface == Surface::Page;
        // The grounds of its lines go from edge to edge.
        let is_diff = matches!(children, [UiNode::Diff { .. }]);
        let (edge, (inset_x, inset_y)) = if is_diff {
            let edge = if on_page { 0 } else { list_edge(theme).min(2) };
            (edge, (edge, edge))
        } else if on_page {
            (0, (page_margin(theme), page_top(theme)))
        } else {
            let edge = list_edge(theme).min(2);
            (edge, (edge + px(theme.field_pad), edge + 6))
        };
        let visible_h = rect.h - inset_y * 2;
        let full_w = rect.w - inset_x * 2;
        let mut bar = ScrollArea::bar_at_edge(rect, edge, theme);
        if on_page && total(&heights(children, full_w, theme), gap) <= visible_h {
            bar = Rect { x: rect.right(), w: 0, ..bar };
        }
        let content_w = (full_w - bar.w).max(0);
        let heights = heights(children, content_w, theme);
        let content_h = total(&heights, gap);
        let area = ScrollArea::new(rect, bar, content_h, visible_h, offset, theme);
        let top = rect.y + inset_y - area.offset;
        let shown = Rect::new(rect.x, rect.y, rect.w - bar.w, rect.h).inset(edge);
        let content = Rect::new(rect.x + inset_x, top, content_w, content_h);
        if let [photo @ UiNode::BitmapBox { fit: PictureFit::Width, .. }] = children
            && on_page
        {
            self.add(photo, rect, inside, Parts::Around);
        }
        self.add(node, rect, inside, Parts::Scroll(area));
        let surface = if on_page { Surface::Face } else { Surface::Field };
        let within = Inside { clip: shown.intersect(inside.clip), surface, ..inside };
        self.stack(children, &heights, content, gap, within);
    }
}

//! Gives every widget its box, from the outside in.

use std::borrow::Cow;

use os_core::{Theme, UiNode};

use super::fit::{fitted_heights, heights, row_sizes, split_gap, split_widths, total};
use super::flow::{Fragment, flow, is_words};
use super::flush::{PAGE_TOP, text_margin};
use super::rows::{list_rows, radio_boxes, tab_boxes, table_rows};
use super::scroll::ScrollArea;
use super::size::{
    gap_or_default, group_top, is_menu_bar, is_tall, is_wide, natural_size, tab_page, text_lines,
};
use super::slider::{SliderPart, SliderRange};
use super::text_area::{Lettering, TextArea};
use super::{Parts, Placed, Surface};
use crate::ui::font::{LETTER, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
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
}

impl<'a, 'v> Placer<'a, 'v> {
    pub fn new(theme: &'v Theme, view: &'v ViewState) -> Self {
        Placer { theme, view, placed: Vec::new() }
    }

    pub fn add(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>, parts: Parts) {
        let Inside { window, clip, surface } = inside;
        self.placed.push(Placed { node: Cow::Borrowed(node), rect, clip, window, surface, parts });
    }

    /// Places a widget and everything in it.
    pub fn place(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let pad = i32::from(theme.pad);
        let Rect { x, y, w, h } = rect;
        match node {
            UiNode::Window { .. } => self.place_window(node, rect, inside, true),
            UiNode::Row { .. } if is_menu_bar(node) => self.place_menu_bar(node, rect, inside),
            UiNode::Row { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                let gap = gap_or_default(*gap, theme);
                let mut child_x = x;
                for (child, size) in children.iter().zip(row_sizes(children, w, gap, theme)) {
                    let child_h = if is_tall(child) { h } else { size.h };
                    // The height of a text is without the space below its letters. This puts them
                    // on the same line as the label of a button.
                    let below = i32::from(matches!(child, UiNode::Text { .. }));
                    // Columns start at the top, so that a table made of them has straight lines.
                    let is_column = matches!(child, UiNode::Column { .. });
                    let child_y = if is_column { y } else { y + centered(h + below, child_h) };
                    self.place(child, Rect::new(child_x, child_y, size.w, child_h), inside);
                    child_x += size.w + gap;
                }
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
            UiNode::SplitPane { ratio, left, right } => {
                let (left_w, right_w) = split_widths(w, *ratio, theme);
                let gap = split_gap(theme);
                let divider = Rect::new(x + left_w + gap / 2, y, 1, h);
                self.add(node, rect, inside, Parts::Divider(divider));
                self.place(left, Rect::new(x, y, left_w, h), inside);
                self.place(right, Rect::new(x + left_w + gap, y, right_w, h), inside);
            }
            UiNode::Tabs { labels, children, .. } => {
                self.add(node, rect, inside, Parts::Options(tab_boxes(rect, labels, theme)));
                let page = tab_page(rect, theme);
                let on_page = Inside { surface: Surface::Face, ..inside };
                self.place_column(children, page, i32::from(theme.gap), on_page);
            }
            UiNode::Group { children, .. } => {
                self.add(node, rect, inside, Parts::None);
                let top = group_top(theme);
                let content = Rect::new(x + pad, y + top, w - pad * 2, h - top - pad + 1);
                self.place_column(children, content, i32::from(theme.gap), inside);
            }
            UiNode::Scroll { id, follow, children } => {
                let offset = self.scroll_start(inside.window, id, *follow);
                self.place_scroll(node, children, rect, inside, offset);
            }
            UiNode::Terminal { .. } => self.place_terminal(node, rect, inside),
            UiNode::Preview { .. } => {
                // A cell of a grid can be wider than the picture.
                let rect = Rect { w: w.min(natural_size(node, w, theme).w), ..rect };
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
            UiNode::List { id, items, .. } => {
                Parts::Rows(list_rows(rect, items.len(), view.scroll_offset(window, id), theme))
            }
            UiNode::Table { id, .. } => {
                Parts::Rows(table_rows(rect, node, view.scroll_offset(window, id), theme))
            }
            UiNode::Radio { options, .. } => Parts::Options(radio_boxes(rect, options.len())),
            UiNode::Input { id, value, rows, plain, style, .. } => {
                let caret = view.is_focused(window, id).then_some(view.caret);
                let look = if *plain {
                    Lettering::plain(theme, *style, (0, 0))
                } else {
                    Lettering::in_box(theme, *style)
                };
                Parts::TextArea(if *rows > 1 {
                    let offset = view.scroll_offset(window, id);
                    TextArea::with_lines(value, rect, offset, caret, look, theme)
                } else {
                    let shown = rect.inset(look.edge);
                    TextArea::with_one_line(value, rect, shown, caret, look)
                })
            }
            UiNode::Slider { id, value, min, max, step } => {
                let range = SliderRange { min: *min, max: *max, step: *step };
                let sliding = view.sliding.as_ref().filter(|(key, _)| key.is(window, id));
                Parts::Slider(SliderPart::new(rect, sliding.map_or(*value, |it| it.1), range))
            }
            _ => Parts::None,
        }
    }

    /// The menu bar of a window: menus from the left and texts from the right.
    pub fn place_menu_bar(&mut self, bar: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        self.add(bar, rect, inside, Parts::MenuBar);
        let on_bar = Inside { surface: Surface::MenuBar, ..inside };
        // Every menu has 6 pixels before its label, which then lines up with what is below.
        let pad = i32::from(self.theme.pad);
        let margins = if is_smooth(self.theme) { (pad - 6, pad) } else { (2, 5) };
        let (mut left, mut right) = (rect.x + margins.0, rect.right() - margins.1);
        for child in bar.children() {
            if let UiNode::Text { content, .. } = child {
                let text_w = text_width(self.theme.body_font.into(), content);
                right -= text_w;
                let y = rect.y + centered(rect.h, LETTER);
                self.place(child, Rect::new(right, y, text_w + 2, LETTER), on_bar);
                right -= 10;
            } else {
                let size = natural_size(child, rect.w, self.theme);
                // Menus touch each other. Anything else was put there by an app or an agent.
                let is_menu = matches!(child, UiNode::Menu { .. });
                let (w, h, gap) = if is_menu {
                    (size.w, rect.h, 0)
                } else {
                    (size.w.min(rect.w / 4), size.h.min(rect.h - 3), i32::from(self.theme.gap))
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
        let gap = i32::from(theme.gap);
        let on_page = inside.surface == Surface::Page;
        let (edge, (inset_x, inset_y)) = match (on_page, is_smooth(theme)) {
            (true, _) => (0, (text_margin(theme), PAGE_TOP)),
            (false, true) => (2, (8, 6)),
            (false, false) => (2, (4, 4)),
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
        self.add(node, rect, inside, Parts::Scroll(area));
        let surface = if on_page { Surface::Face } else { Surface::Field };
        let within = Inside { clip: shown.intersect(inside.clip), surface, ..inside };
        self.stack(children, &heights, content, gap, within);
    }
}

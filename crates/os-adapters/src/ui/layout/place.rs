//! Gives every widget its box, from the outside in.

use std::borrow::Cow;

use os_core::{Theme, UiNode};

use super::rows::{list_rows, radio_boxes, tab_boxes, table_rows};
use super::scroll::ScrollArea;
use super::size::{
    bar_height, fitted_heights, gap_or_default, heights, is_menu_bar, is_tall, is_wide,
    natural_size, row_sizes, split_widths, tab_height, text_lines, total,
};
use super::text_area::TextArea;
use super::window::{WindowPart, content_top, split_content};
use super::{Parts, Placed, Surface};
use crate::ui::font::{Face, LETTER, LINE, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::{MAGIC_BAR, ViewState, WINDOW_BODY};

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

    fn add(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>, parts: Parts) {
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
                    let child_y = y + centered(h, child_h);
                    self.place(child, Rect::new(child_x, child_y, size.w, child_h), inside);
                    child_x += size.w + gap;
                }
            }
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                self.place_column(children, rect, gap_or_default(*gap, theme), inside);
            }
            UiNode::SplitPane { ratio, left, right } => {
                let (left_w, right_w) = split_widths(w, *ratio);
                let divider = Rect::new(x + left_w + 2, y, 1, h);
                self.add(node, rect, inside, Parts::Divider(divider));
                self.place(left, Rect::new(x, y, left_w, h), inside);
                self.place(right, Rect::new(x + left_w + 5, y, right_w, h), inside);
            }
            UiNode::Tabs { labels, children, .. } => {
                self.add(node, rect, inside, Parts::Options(tab_boxes(rect, labels, theme)));
                let tab_h = tab_height(theme);
                let page = Rect::new(x, y + tab_h, w, h - tab_h).inset(pad);
                let on_page = Inside { surface: Surface::Face, ..inside };
                self.place_column(children, page, i32::from(theme.gap), on_page);
            }
            UiNode::Group { children, .. } => {
                self.add(node, rect, inside, Parts::None);
                let content = Rect::new(x + pad, y + LINE + 1, w - pad * 2, h - LINE - pad);
                self.place_column(children, content, i32::from(theme.gap), inside);
            }
            UiNode::Scroll { id, children } => {
                let offset = self.view.scroll_offset(inside.window, id);
                self.place_scroll(node, children, rect, inside, offset);
            }
            _ => {
                let parts = self.leaf_parts(node, rect, inside.window);
                self.add(node, rect, inside, parts);
            }
        }
    }

    /// The clickable and measured parts of a widget without children.
    fn leaf_parts(&self, node: &UiNode, rect: Rect, window: &str) -> Parts {
        let (theme, view) = (self.theme, self.view);
        let Rect { x, y, w, h } = rect;
        let face = Face::from(theme.body_font);
        match node {
            UiNode::Text { content, style } => Parts::Lines(text_lines(theme, content, *style, w)),
            UiNode::List { id, items, .. } => {
                Parts::Rows(list_rows(rect, items.len(), view.scroll_offset(window, id), theme))
            }
            UiNode::Table { id, headers, rows, .. } => {
                let offset = view.scroll_offset(window, id);
                Parts::Rows(table_rows(rect, headers, rows, offset, theme))
            }
            UiNode::Radio { options, .. } => Parts::Options(radio_boxes(rect, options.len())),
            UiNode::Input { id, value, rows, .. } => {
                let caret = view.is_focused(window, id).then_some(view.caret);
                Parts::TextArea(if *rows > 1 {
                    let offset = view.scroll_offset(window, id);
                    TextArea::editor(value, face, rect, offset, caret, theme)
                } else {
                    TextArea::single_line(value, face, rect.inset(2), x + 5, caret)
                })
            }
            UiNode::MagicBar { value, busy, .. } => {
                let cap = magic_bar_cap(*busy);
                let text_view =
                    Rect::new(x + 18, y + 5, w - 28 - text_width(Face::Thin, cap) - 7, h - 7);
                let draft = view.drafts.get(window).unwrap_or(value);
                let caret = view.is_focused(window, MAGIC_BAR).then_some(view.caret);
                Parts::TextArea(TextArea::single_line(draft, face, text_view, x + 21, caret))
            }
            _ => Parts::None,
        }
    }

    /// Menus from the left and texts, such as the clock, from the right.
    pub fn place_menu_bar(&mut self, bar: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        self.add(bar, rect, inside, Parts::MenuBar);
        let on_bar = Inside { surface: Surface::MenuBar, ..inside };
        let (mut left, mut right) = (rect.x + 2, rect.right() - 5);
        for child in bar.children() {
            if let UiNode::Text { content, .. } = child {
                let text_w = text_width(self.theme.body_font.into(), content);
                right -= text_w;
                let y = rect.y + centered(rect.h, LETTER);
                self.place(child, Rect::new(right, y, text_w + 2, LETTER), on_bar);
                right -= 10;
            } else {
                let size = natural_size(child, rect.w, self.theme);
                let h = if matches!(child, UiNode::Menu { .. }) { rect.h } else { size.h };
                let y = rect.y + centered(rect.h, h);
                self.place(child, Rect::new(left, y, size.w, h), on_bar);
                left += size.w;
            }
        }
    }

    fn place_column(&mut self, children: &'a [UiNode], rect: Rect, gap: i32, inside: Inside<'a>) {
        let heights = fitted_heights(children, rect.w, rect.h, gap, self.theme);
        self.stack(children, &heights, rect, gap, inside);
    }

    fn stack(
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

    fn place_scroll(
        &mut self,
        node: &'a UiNode,
        children: &'a [UiNode],
        rect: Rect,
        inside: Inside<'a>,
        offset: i32,
    ) {
        let theme = self.theme;
        let gap = i32::from(theme.gap);
        let bar = ScrollArea::bar_in_field(rect, theme);
        let content_w = (rect.w - bar.w - 8).max(0);
        let heights = heights(children, content_w, theme);
        let content_h = total(&heights, gap);
        let area = ScrollArea::new(rect, bar, content_h, rect.h - 8, offset, theme);
        let top = rect.y + 4 - area.offset;
        let shown = Rect::new(rect.x + 2, rect.y + 2, content_w + 4, rect.h - 4);
        let content = Rect::new(rect.x + 4, top, content_w, content_h);
        self.add(node, rect, inside, Parts::Scroll(area));
        let in_field =
            Inside { clip: shown.intersect(inside.clip), surface: Surface::Field, ..inside };
        self.stack(children, &heights, content, gap, in_field);
    }

    /// The menu bar touches the title bar and the magic bar touches the bottom. The rest is
    /// padded between them, and scrolls when it does not fit.
    pub fn place_window(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>, plain: bool) {
        let UiNode::Window { title, children, .. } = node else { return };
        let theme = self.theme;
        let (border, pad, gap) =
            (i32::from(theme.border), i32::from(theme.pad), i32::from(theme.gap));
        let (menu_bar, content, magic_bar) = split_content(children);
        let (x, w) = (rect.x + border, (rect.w - border * 2).max(0));
        let mut top = rect.y + content_top(theme);
        let mut bottom = (rect.bottom() - border).max(top);
        let on_face = Inside {
            clip: Rect::new(x, top, w, bottom - top).intersect(inside.clip),
            surface: Surface::Face,
            ..inside
        };
        let menu_top = top;
        if menu_bar.is_some() {
            top += bar_height(theme);
        }
        if let Some(bar) = magic_bar {
            bottom -= natural_size(bar, w, theme).h;
        }

        let space = Rect::new(x, top, w, bottom - top);
        let mut column = space.inset(pad);
        let mut heights = fitted_heights(content, column.w, column.h, gap, theme);
        let mut part = WindowPart::new(rect, title, plain, theme);
        if total(&heights, gap) > column.h && !content.is_empty() {
            let bar_w = i32::from(theme.scrollbar.w);
            column.w = (column.w - bar_w).max(0);
            heights = scrolled_heights(content, column.w, theme);
            let content_h = total(&heights, gap) + pad * 2;
            let bar = Rect::new(space.right() - bar_w, space.y, bar_w, space.h);
            let offset = self.view.scroll_offset(inside.window, WINDOW_BODY);
            let area = ScrollArea::new(space, bar, content_h, space.h, offset, theme);
            column.y -= area.offset;
            part.scroll = Some(area);
        }
        let scrolled = part.scroll.is_some();
        self.add(node, rect, inside, Parts::Window(part));

        if let Some(bar) = menu_bar {
            self.place_menu_bar(bar, Rect::new(x, menu_top, w, bar_height(theme)), on_face);
        }
        let bar_w = if scrolled { i32::from(theme.scrollbar.w) } else { 0 };
        let shown = Rect::new(space.x, space.y, space.w - bar_w, space.h);
        let on_content = Inside { clip: shown.intersect(on_face.clip), ..on_face };
        self.stack(content, &heights, column, gap, on_content);
        if let Some(bar) = magic_bar {
            let h = natural_size(bar, w, theme).h;
            self.place(bar, Rect::new(x, bottom, w, h), on_face);
        }
    }
}

/// The word on the key at the end of the magic bar.
pub fn magic_bar_cap(busy: bool) -> &'static str {
    if busy { "Working" } else { "Enter" }
}

/// Once a window scrolls there is no reason to squeeze lists and editors, only to stop very long
/// ones from pushing everything else away.
fn scrolled_heights(children: &[UiNode], width: i32, theme: &Theme) -> Vec<i32> {
    const TALLEST: i32 = 160;
    let mut heights = heights(children, width, theme);
    for (height, child) in heights.iter_mut().zip(children) {
        if is_tall(child) {
            *height = (*height).clamp(48, TALLEST);
        }
    }
    heights
}

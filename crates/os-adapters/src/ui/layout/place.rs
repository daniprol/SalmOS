//! Gives every widget its box, from the outside in.

use std::borrow::Cow;

use os_core::{Theme, UiNode};

use super::fit::{
    fitted_heights, heights, least_height, row_sizes, split_gap, split_widths, total,
};
use super::flow::{Fragment, flow, is_words};
use super::rows::{list_rows, radio_boxes, tab_boxes, table_rows};
use super::scroll::ScrollArea;
use super::size::{
    bar_height, gap_or_default, group_top, is_menu_bar, is_tall, is_wide, key_face, magic_bar_pad,
    natural_size, tab_page, text_lines,
};
use super::slider::{SliderPart, SliderRange};
use super::text_area::TextArea;
use super::window::{WindowPart, content_top, split_content};
use super::{Parts, Placed, Surface};
use crate::ui::font::{LETTER, text_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::{DESKTOP, MAGIC_BAR, SCROLL_END, ViewState, WINDOW_BODY, WidgetKey};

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
                    // Columns start at the top, so that a table made of them has straight lines.
                    let is_column = matches!(child, UiNode::Column { .. });
                    let child_y = if is_column { y } else { y + centered(h, child_h) };
                    self.place(child, Rect::new(child_x, child_y, size.w, child_h), inside);
                    child_x += size.w + gap;
                }
            }
            UiNode::Column { gap, children } => {
                self.add(node, rect, inside, Parts::None);
                self.place_column(children, rect, gap_or_default(*gap, theme), inside);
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
                let key = WidgetKey::new(inside.window, id);
                let start = if *follow { SCROLL_END } else { 0 };
                let offset = self.view.scroll.get(&key).copied().unwrap_or(start);
                self.place_scroll(node, children, rect, inside, offset);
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

    /// The clickable and measured parts of a widget without children.
    fn leaf_parts(&self, node: &UiNode, rect: Rect, window: &str) -> Parts {
        let (theme, view) = (self.theme, self.view);
        match node {
            UiNode::Text { content, style } => {
                Parts::Lines(text_lines(theme, content, *style, rect.w))
            }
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
                    TextArea::editor(value, rect, offset, caret, theme)
                } else {
                    TextArea::single_line(value, rect, rect.inset(2), caret, theme)
                })
            }
            UiNode::Slider { id, value, min, max, step } => {
                let range = SliderRange { min: *min, max: *max, step: *step };
                let sliding = view.sliding.as_ref().filter(|(key, _)| key.is(window, id));
                Parts::Slider(SliderPart::new(rect, sliding.map_or(*value, |it| it.1), range))
            }
            UiNode::MagicBar { value, busy, .. } => {
                let (field, key) = magic_bar_boxes(rect, theme, magic_bar_key(window, *busy, view));
                let left = field.x + 2;
                let text_view = Rect::new(left, field.y, key.x - 3 - left, field.h);
                let draft = view.drafts.get(window).unwrap_or(value);
                let caret = view.is_focused(window, MAGIC_BAR).then_some(view.caret);
                Parts::TextArea(TextArea::single_line(draft, field, text_view, caret, theme))
            }
            _ => Parts::None,
        }
    }

    /// Menus from the left and texts, such as the clock, from the right.
    pub fn place_menu_bar(&mut self, bar: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        self.add(bar, rect, inside, Parts::MenuBar);
        let on_bar = Inside { surface: Surface::MenuBar, ..inside };
        // Every menu has 6 pixels before its label, which then lines up with what is below.
        let margins = match (is_smooth(self.theme), inside.window.is_empty()) {
            (false, _) => (2, 5),
            (true, true) => (4, 10),
            (true, false) => (i32::from(self.theme.pad) - 6, i32::from(self.theme.pad)),
        };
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
        let (inset_x, inset_y) = if is_smooth(theme) { (8, 6) } else { (4, 4) };
        let content_w = (rect.w - bar.w - inset_x * 2).max(0);
        let heights = heights(children, content_w, theme);
        let content_h = total(&heights, gap);
        let area = ScrollArea::new(rect, bar, content_h, rect.h - inset_y * 2, offset, theme);
        let top = rect.y + inset_y - area.offset;
        let shown = Rect::new(rect.x + 2, rect.y + 2, content_w + inset_x * 2 - 4, rect.h - 4);
        let content = Rect::new(rect.x + inset_x, top, content_w, content_h);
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
pub fn magic_bar_key(window: &str, busy: bool, view: &ViewState) -> &'static str {
    match window {
        _ if busy => "Working",
        DESKTOP if view.is_asking() => "Enter",
        DESKTOP if cfg!(target_os = "macos") => "Cmd+Shift+K",
        DESKTOP => "Ctrl+Shift+K",
        _ => "Enter",
    }
}

/// The input of a magic bar, and the key at its end.
pub fn magic_bar_boxes(bar: Rect, theme: &Theme, key: &str) -> (Rect, Rect) {
    let pad = magic_bar_pad(theme);
    let left = bar.x + pad + 16;
    let field_w = bar.right() - 4 - pad / 3 - left;
    let field = Rect::new(left, bar.y + 5 + pad / 2, field_w, bar.h - 7 - pad);
    let (space, key_h) = if is_smooth(theme) { (6, 12) } else { (7, 10) };
    let key_w = text_width(key_face(theme), key) + space;
    let key_y = field.y + centered(field.h, key_h);
    (field, Rect::new(field.right() - 3 - key_w, key_y, key_w, key_h))
}

/// Once a window scrolls there is no reason to squeeze lists and editors, only to stop very long
/// ones from pushing everything else away.
fn scrolled_heights(children: &[UiNode], width: i32, theme: &Theme) -> Vec<i32> {
    const TALLEST: i32 = 160;
    let mut heights = heights(children, width, theme);
    for (height, child) in heights.iter_mut().zip(children) {
        if is_tall(child) {
            *height = (*height).clamp(48, TALLEST).max(least_height(child, width, theme));
        }
    }
    heights
}

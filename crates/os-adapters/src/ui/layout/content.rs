//! Puts the content of a window in its frame, and scrolls it when it does not fit.

use os_core::{Theme, UiNode};

use super::fit::{fitted_heights, heights, least_height, total};
use super::flush::{self, page_heights};
use super::place::{Inside, Placer};
use super::scroll::ScrollArea;
use super::size::{bar_height, is_tall, natural_size};
use super::window::{
    WindowContent, WindowPart, content_top, error_height, error_inset, split_content,
};
use super::{Parts, Surface};
use crate::ui::rect::Rect;
use crate::ui::view_state::WINDOW_BODY;

/// The space around the content and between its widgets. A `flush` window has none.
fn around_content(flush: bool, theme: &Theme) -> (i32, i32) {
    if flush { (0, 0) } else { (theme.pad.into(), theme.gap.into()) }
}

/// The height that a window needs to show all of its content.
pub fn window_height(window: &UiNode, width: i32, theme: &Theme) -> i32 {
    let UiNode::Window { children, flush, .. } = window else { return 0 };
    let content = split_content(children);
    let border = i32::from(theme.border);
    let (pad, gap) = around_content(*flush, theme);
    let menu_h = if content.menu_bar.is_some() { bar_height(theme) } else { 0 };
    let error_h = error_height(content.error, width - border * 2, theme);
    let content_w = width - (border + pad) * 2;
    let content_h = if *flush {
        content.children.iter().map(|it| flush::natural_height(it, content_w, theme)).sum()
    } else {
        total(&heights(content.children, content_w, theme), gap)
    };
    content_top(theme) + menu_h + pad + content_h + pad + error_h + border
}

impl<'a> Placer<'a, '_> {
    /// The menu bar touches the title bar. The rest is padded below it, and scrolls when it does
    /// not fit.
    pub fn place_window(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>, plain: bool) {
        let UiNode::Window { title, children, flush, .. } = node else { return };
        let theme = self.theme;
        let border = i32::from(theme.border);
        let (pad, gap) = around_content(*flush, theme);
        let WindowContent { menu_bar, children: content, error, .. } = split_content(children);
        let (x, w) = (rect.x + border, (rect.w - border * 2).max(0));
        let mut top = rect.y + content_top(theme);
        let bottom = (rect.bottom() - border).max(top);
        let on_face = Inside {
            clip: Rect::new(x, top, w, bottom - top).intersect(inside.clip),
            surface: Surface::Face,
            ..inside
        };
        let menu_top = top;
        if menu_bar.is_some() {
            top += bar_height(theme);
        }

        let error_h = error_height(error, w, theme).min(bottom - top);
        let space = Rect::new(x, top, w, bottom - top - error_h);
        let mut column = space.inset(pad);
        let mut heights = if *flush {
            page_heights(content, column.w, column.h, gap, theme)
        } else {
            fitted_heights(content, column.w, column.h, gap, theme)
        };
        let mut part = WindowPart::new(rect, title, plain, theme);
        if total(&heights, gap) > column.h && !content.is_empty() {
            let bar_w = i32::from(theme.scrollbar.w);
            column.w = (column.w - bar_w).max(0);
            heights = scrolled_heights(content, column.w, *flush, theme);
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
        if let Some(error) = error {
            let inset = error_inset(theme);
            let line = Rect::new(x + inset, space.bottom(), w - inset * 2, error_h - 5);
            self.place(error, line, on_face);
        }
        let bar_w = if scrolled { i32::from(theme.scrollbar.w) } else { 0 };
        let shown = Rect::new(space.x, space.y, space.w - bar_w, space.h);
        let on_content = Inside { clip: shown.intersect(on_face.clip), ..on_face };
        if !flush {
            return self.stack(content, &heights, column, gap, on_content);
        }
        for (child, h) in content.iter().zip(heights) {
            self.place_on_page(child, Rect { h, ..column }, on_content);
            column.y += h;
        }
    }
}

/// Once a window scrolls there is no reason to squeeze lists and editors, only to stop very long
/// ones from pushing everything else away.
fn scrolled_heights(children: &[UiNode], width: i32, flush: bool, theme: &Theme) -> Vec<i32> {
    const TALLEST: i32 = 160;
    let height_of = |child| {
        let (natural, least) = if flush {
            (flush::natural_height(child, width, theme), flush::least_height(child, width, theme))
        } else {
            (natural_size(child, width, theme).h, least_height(child, width, theme))
        };
        if is_tall(child) { natural.clamp(48, TALLEST).max(least) } else { natural }
    };
    children.iter().map(height_of).collect()
}

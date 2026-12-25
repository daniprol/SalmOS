//! Widgets that hold other widgets. Their children are drawn afterwards, on top.

use os_core::Theme;
use os_core::theme::Bevel;

use super::ink;
use super::shapes::{field, is_flat, panel, raised, scroll_bar};
use crate::ui::canvas::Canvas;
use crate::ui::font::{LETTER, text_width};
use crate::ui::layout::{Parts, Placed, Surface, tab_height};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::ViewState;

/// A `Row` that is a menu bar. Other rows have nothing to draw.
pub fn menu_bar(canvas: &mut Canvas, theme: &Theme, placed: &Placed) {
    if placed.parts != Parts::MenuBar {
        return;
    }
    let colors = &theme.colors;
    let line = match theme.bevel {
        Bevel::Thick => colors.shadow,
        Bevel::Drop => colors.menu,
        Bevel::Flat | Bevel::Boxed => colors.frame,
    };
    let Rect { x, w, .. } = placed.rect;
    canvas.rect(placed.rect, colors.menu);
    canvas.rect(Rect::new(x, placed.rect.bottom() - 1, w, 1), line);
}

pub fn split_pane(canvas: &mut Canvas, theme: &Theme, placed: &Placed) {
    let Parts::Divider(line) = placed.parts else { return };
    canvas.rect(line, if is_flat(theme) { theme.colors.frame } else { theme.colors.shadow });
}

pub fn scroll(canvas: &mut Canvas, theme: &Theme, placed: &Placed) {
    let Parts::Scroll(area) = &placed.parts else { return };
    field(canvas, theme, placed.rect);
    scroll_bar(canvas, theme, area);
}

pub fn group(canvas: &mut Canvas, theme: &Theme, placed: &Placed, label: &str) {
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    let (top, frame_h) = (y + 4, h - 5);
    if is_flat(theme) {
        canvas.edge(Rect::new(x, top, w, frame_h), colors.frame, colors.frame);
    } else {
        // Two lines, one pixel apart, look like a groove.
        canvas.edge(Rect::new(x + 1, top + 1, w - 1, frame_h), colors.hilite, colors.hilite);
        canvas.edge(Rect::new(x, top, w - 1, frame_h), colors.shadow, colors.shadow);
        canvas.rect(Rect::new(x + w - 1, top, 1, frame_h + 1), colors.hilite);
    }
    let ground = if placed.surface == Surface::Field { colors.field } else { colors.face };
    let face = theme.control_font.into();
    canvas.rect(Rect::new(x + 6, y, text_width(face, label) + 5, 9), ground);
    canvas.text(x + 9, y, label, face, ink(theme, placed.surface));
}

pub fn tabs(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    labels: &[String],
    selected: usize,
) {
    let Parts::Options(boxes) = &placed.parts else { return };
    let tab_h = tab_height(theme);
    let edge = if is_flat(theme) { 1 } else { 2 };
    let Rect { x, y, w, h } = placed.rect;
    panel(canvas, theme, Rect::new(x, y + tab_h - edge, w, h - tab_h + edge));

    let clip = canvas.clip();
    for (index, (tab, label)) in boxes.iter().zip(labels).enumerate() {
        let on = index == selected;
        tab_shape(canvas, theme, *tab, on, edge);
        let colors = &theme.colors;
        let (color, lower) = match (theme.bevel, on) {
            (Bevel::Drop, true) => (colors.select_text, 0),
            (Bevel::Drop, false) => (colors.button_text, 0),
            (_, true) => (colors.text, 0),
            (_, false) => (colors.button_text, 1),
        };
        let text_y = y + centered(tab_h, LETTER) + lower;
        canvas.text(tab.x + 6, text_y, label, theme.control_font.into(), color);
        let focused = placed.id().is_some_and(|id| view.is_focused(placed.window, id));
        if on && focused {
            canvas.dotted(Rect::new(tab.x + 3, y + 2, tab.w - 6, tab_h - 4), color);
        }
        canvas.set_clip(clip);
    }
}

/// The selected tab is higher and open at the bottom, so that it joins its page.
fn tab_shape(canvas: &mut Canvas, theme: &Theme, tab: Rect, on: bool, edge: i32) {
    let colors = &theme.colors;
    let lower = if on { 0 } else { 2 };
    let shape = Rect::new(tab.x, tab.y + lower, tab.w, tab.h - lower);
    if theme.bevel == Bevel::Drop {
        let fill = if on { colors.select } else { colors.button };
        canvas.rect(Rect { h: shape.h - 1, ..shape }, fill);
        return;
    }
    let clip = canvas.clip();
    let shown = Rect { h: if on { shape.h } else { shape.h - edge }, ..shape };
    canvas.set_clip(shown.intersect(clip));
    let fill = if on { colors.face } else { colors.button };
    let radius = i32::from(theme.radius).min(2);
    raised(canvas, theme, Rect { h: shape.h + 6, ..shape }, fill, false, radius);
    canvas.set_clip(clip);
    if on {
        let line = if theme.bevel == Bevel::Flat { i32::from(theme.line) } else { 1 };
        let opening = Rect::new(tab.x + line, tab.bottom() - edge, tab.w - line * 2, edge);
        canvas.rect(opening, colors.face);
    }
}

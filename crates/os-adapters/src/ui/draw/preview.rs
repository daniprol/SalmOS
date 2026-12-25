//! A small desktop in another theme: its wallpaper, a window, an icon and the taskbar. The parts are
//! drawn by the same functions as the real ones, so a theme can't look better here than it is.

use std::borrow::Cow;

use os_core::theme::{BarPlace, Primary, SoftShadow, TitleBar};
use os_core::{IconName, Theme, UiNode};

use super::shapes::raised;
use super::smooth::field_radius;
use super::{ink, is_focused, is_hovered, taskbar, window};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::{Face, shorten, text_width};
use crate::ui::layout::preview::{PICTURE_H, picture_rect};
use crate::ui::layout::{Parts, Placed, Surface, WindowPart};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

const BAR_H: i32 = 12;
/// Title bars are at most this high here, because the window is so small.
const TITLE_H: u8 = 15;

pub fn preview(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Preview { theme: id, label, selected, .. } = &*placed.node else { return };
    // Everything outside the clip is at its edge.
    if placed.rect.inset(-3).intersect(canvas.clip()).h == 0 {
        return;
    }
    let (colors, smooth) = (&theme.colors, is_smooth(theme));
    let rect = picture_rect(placed.rect);
    let radius = if smooth { field_radius(theme).min(6.0) } else { 0.0 };
    let scale = canvas.scale;
    let picture = canvas.previews.picture(id, rect.w, |other| miniature(other, rect.w, scale));
    match picture {
        Some(pixels) => canvas.copy_round(rect, radius, &pixels),
        None => canvas.fill_round(rect, radius, Fill::solid(colors.button)),
    }

    let hovered = is_hovered(view, placed);
    if smooth {
        canvas.ring(rect, radius, canvas.hair(1.0), colors.frame, 1.0);
        if *selected || hovered {
            let alpha = if *selected { 1.0 } else { 0.4 };
            canvas.ring(rect.inset(-3), radius + 3.0, 2.0, colors.select, alpha);
        }
    } else {
        canvas.edge(rect, colors.dark, colors.dark);
        if *selected {
            canvas.edge(rect.inset(-1), colors.select, colors.select);
            canvas.edge(rect.inset(-2), colors.select, colors.select);
        } else if hovered {
            canvas.dotted(rect.inset(-2), colors.select);
        }
    }

    let face = Face::from(theme.body_font);
    let label = shorten(face, label, rect.w - 4);
    let (label_w, label_y) = (text_width(face, &label), rect.bottom() + 5);
    let label_x = rect.x + centered(rect.w, label_w);
    let mut color = ink(theme, placed.surface);
    if is_focused(view, placed) {
        let ground = Rect::new(label_x - 4, label_y - 2, label_w + 8, 12);
        canvas.round(ground, if smooth { 4 } else { 0 }, colors.select);
        color = colors.select_text;
    }
    canvas.text(label_x, label_y, &label, face, color);
}

/// The desktop, `w` logical pixels wide, as pixels of the screen.
fn miniature(theme: &Theme, w: i32, scale: i32) -> Vec<u32> {
    let theme = &smaller(theme);
    let mut canvas = Canvas::with_scale(w, PICTURE_H, scale as u32);
    canvas.begin(theme);
    let at_top = theme.bar == BarPlace::Top;
    let bar = Rect::new(0, if at_top { 0 } else { PICTURE_H - BAR_H }, w, BAR_H);
    let desk = Rect::new(0, if at_top { BAR_H } else { 0 }, w, PICTURE_H - BAR_H);
    canvas.icon(desk.right() - 21, desk.y + 6, IconName::Folder, theme);
    small_window(&mut canvas, theme, Rect::new(7, desk.y + 4, w - 35, desk.h - 9));
    small_taskbar(&mut canvas, theme, bar);
    canvas.pixels
}

/// The same look with less of what depends on the size of a window.
fn smaller(theme: &Theme) -> Theme {
    let SoftShadow { blur, y, opacity } = theme.soft_shadow;
    Theme {
        title: TitleBar { h: theme.title.h.min(TITLE_H), ..theme.title.clone() },
        window_radius: theme.window_radius.div_ceil(2),
        shadow: theme.shadow.min(3),
        soft_shadow: SoftShadow { blur: blur / 2, y: y / 2, opacity },
        ..theme.clone()
    }
}

fn small_window(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let colors = &theme.colors;
    let part = WindowPart::new(rect, "Aa", false, theme);
    let (body, top) = (part.body, part.title_bar.bottom());
    let node = UiNode::window("Aa", Vec::new());
    window::window(
        canvas,
        theme,
        &ViewState::default(),
        &placed(node, rect, Parts::Window(part)),
        true,
    );

    let inside = Rect::new(body.x + 8, top, body.w - 16, body.bottom() - top);
    for (line, share) in [(0, 100), (1, 62)] {
        let line = Rect::new(inside.x, inside.y + 5 + line * 5, inside.w * share / 100, 2);
        canvas.rect(line, colors.dim);
    }
    let button = Rect::new(inside.right() - 24, inside.bottom() - 13, 24, 8);
    let radius = i32::from(theme.radius);
    if is_smooth(theme) || theme.primary == Primary::Fill {
        raised(canvas, theme, button, colors.select, false, radius.min(4));
    } else {
        raised(canvas, theme, button, colors.button, false, radius.min(2));
    }
}

fn small_taskbar(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let colors = &theme.colors;
    let row = UiNode::Row { gap: None, children: Vec::new() };
    taskbar::ground(canvas, theme, &placed(row, rect, Parts::None));
    let radius = i32::from(theme.radius.min(3));
    let y = rect.y + 3;
    canvas.round(Rect::new(4, y, 7, 7), radius.min(2), colors.icon_fill);
    canvas.round(Rect::new(15, y, 26, 7), radius, colors.select);
    canvas.round(Rect::new(rect.w - 22, y, 18, 7), radius, colors.agent);
}

fn placed(node: UiNode, rect: Rect, parts: Parts) -> Placed<'static> {
    let node = Cow::Owned(node);
    Placed { node, rect, clip: rect, window: "", surface: Surface::Face, parts }
}

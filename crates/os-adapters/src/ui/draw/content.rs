//! Widgets that only show something.

use os_core::theme::WallpaperKind;
use os_core::theme::{Bevel, Color};
use os_core::{IconName, TextStyle, Theme};

use super::ink;
use super::shapes::{field, is_flat};
use crate::ui::canvas::Canvas;
use crate::ui::font::{Face, LINE, text_width};
use crate::ui::icons::{self, ICON_SIZE};
use crate::ui::layout::{Parts, Placed, Surface, text_look};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::ViewState;

pub fn text(canvas: &mut Canvas, theme: &Theme, placed: &Placed, content: &str, style: TextStyle) {
    let Parts::Lines(lines) = &placed.parts else { return };
    let (face, scale) = text_look(theme, style);
    let Rect { mut x, mut y, .. } = placed.rect;
    let mut color = ink(theme, placed.surface);
    if style == TextStyle::Dim && placed.surface == Surface::Face {
        color = theme.colors.dim;
    }
    if style == TextStyle::Error {
        let widths = lines.iter().map(|line| text_width(face, &content[line.clone()]));
        let w = widths.max().unwrap_or(0) + 7;
        let label = Rect::new(x, y - 2, w, lines.len() as i32 * LINE + 2);
        canvas.rect(label, theme.colors.warn_text);
        canvas.rect(label.inset(1), theme.colors.warn);
        color = theme.colors.warn_text;
        x += 4;
        y += 1;
    }
    let clip = canvas.clip();
    for line in lines {
        if y >= clip.bottom() {
            break;
        }
        if y + LINE * scale > clip.y {
            canvas.scaled_text(x, y, &content[line.clone()], face, color, scale);
        }
        y += LINE * scale;
    }
}

pub fn icon(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    name: IconName,
    label: &str,
) {
    let colors = &theme.colors;
    let Rect { x, y, w, .. } = placed.rect;
    canvas.picture(x + centered(w, ICON_SIZE), y, icons::icon(name), |ch| match ch {
        '#' => Some(colors.icon_ink),
        'o' => Some(colors.icon_paper),
        '+' => Some(colors.icon_fill),
        _ => None,
    });

    let face = Face::from(theme.body_font);
    let label_w = text_width(face, label);
    let label_x = x + centered(w, label_w);
    let ground = Rect::new(label_x - 2, y + 18, label_w + 3, 10);
    let mut color = ink(theme, placed.surface);
    if placed.id().is_some_and(|id| view.is_focused(placed.window, id)) {
        canvas.rect(ground, colors.select);
        color = colors.select_text;
    } else if theme.wallpaper.kind == WallpaperKind::Dither && placed.surface == Surface::Desktop {
        canvas.rect(ground, colors.desktop);
    }
    canvas.text(label_x, y + 19, label, face, color);
}

pub fn progress(canvas: &mut Canvas, theme: &Theme, rect: Rect, value: f32, max: f32) {
    field(canvas, theme, rect);
    let edge = match theme.bevel {
        Bevel::Drop => 0,
        Bevel::Flat => i32::from(theme.line) + 1,
        Bevel::Thick | Bevel::Boxed => 2,
    };
    let done = progress_share(value, max);
    let Rect { x, y, w, h } = rect;
    let filled = (((w - edge * 2).max(0)) as f32 * done).round() as i32;
    if theme.bevel == Bevel::Thick {
        for block in (0..=filled - 6).step_by(8) {
            let block = Rect::new(x + edge + 1 + block, y + 3, 6, h - 6);
            canvas.rect(block, theme.colors.select);
        }
    } else {
        canvas.rect(Rect::new(x + edge, y + edge, filled, h - edge * 2), theme.colors.select);
    }
}

/// How much is done, from 0 to 1. Numbers that make no sense count as nothing.
pub fn progress_share(value: f32, max: f32) -> f32 {
    let share = value / max;
    if share.is_finite() { share.clamp(0.0, 1.0) } else { 0.0 }
}

pub fn separator(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let Rect { x, y, w, .. } = rect;
    if is_flat(theme) {
        canvas.rect(Rect::new(x, y + 1, w, 1), theme.colors.frame);
    } else {
        canvas.rect(Rect::new(x, y + 1, w, 1), theme.colors.shadow);
        canvas.rect(Rect::new(x, y + 2, w, 1), theme.colors.hilite);
    }
}

/// Missing pixels stay empty and extra ones are ignored.
pub fn bitmap(canvas: &mut Canvas, theme: &Theme, rect: Rect, width: u32, pixels: &[u32]) {
    field(canvas, theme, rect);
    let clip = canvas.clip();
    let inside = rect.inset(2);
    canvas.set_clip(inside.intersect(clip));
    let rows = pixels.chunks(width.max(1) as usize).take(inside.h as usize);
    for (row, y) in rows.zip(inside.y..) {
        for (pixel, x) in row.iter().take(inside.w as usize).zip(inside.x..) {
            canvas.set(x, y, Color(pixel & 0xff_ffff));
        }
    }
    canvas.set_clip(clip);
}

//! Widgets that only show something.

use os_core::theme::{Bevel, WallpaperKind};
use os_core::{IconName, TextAlign, TextStyle, Theme};

use super::shapes::{field, is_flat};
use super::smooth::{self, hover_patch};
use super::{ink, is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::font::{Face, text_width};
use crate::ui::icons::ICON_SIZE;
use crate::ui::layout::{Parts, Placed, Surface, line_height, text_look};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

pub fn text(
    canvas: &mut Canvas,
    theme: &Theme,
    placed: &Placed,
    content: &str,
    style: TextStyle,
    align: TextAlign,
) {
    let Parts::Lines(lines) = &placed.parts else { return };
    let (face, scale) = text_look(theme, style);
    let line_h = line_height(theme);
    let Rect { mut x, mut y, .. } = placed.rect;
    let mut color = ink(theme, placed.surface);
    if style == TextStyle::Dim && placed.surface == Surface::Face {
        color = theme.colors.dim;
    }
    if style == TextStyle::Error {
        let widths = lines.iter().map(|line| text_width(face, &content[line.clone()]));
        let w = widths.max().unwrap_or(0) + 7;
        let lines_h = lines.len() as i32 * line_h;
        if is_smooth(theme) {
            canvas.round(Rect::new(x, y - 2, w + 1, lines_h), 3, theme.colors.warn);
        } else {
            let label = Rect::new(x, y - 2, w, lines_h + 2);
            canvas.rect(label, theme.colors.warn_text);
            canvas.rect(label.inset(1), theme.colors.warn);
        }
        color = theme.colors.warn_text;
        x += 4;
        y += 1;
    }
    let clip = canvas.clip();
    for line in lines {
        if y >= clip.bottom() {
            break;
        }
        if y + line_h * scale > clip.y {
            let line = &content[line.clone()];
            let line_x = match align {
                TextAlign::Left => x,
                TextAlign::Right => placed.rect.right() - text_width(face, line) * scale,
            };
            canvas.scaled_text(line_x, y, line, face, color, scale);
        }
        y += line_h * scale;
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
    let smooth = is_smooth(theme);
    let mut color = ink(theme, placed.surface);
    let icon_x = x + centered(w, ICON_SIZE);
    if smooth && is_hovered(view, placed) {
        hover_patch(canvas, Rect::new(icon_x, y, ICON_SIZE, ICON_SIZE).inset(-3), 7.0, color);
    }
    canvas.icon(icon_x, y, name, theme);

    let face = Face::from(theme.body_font);
    let label_w = text_width(face, label);
    let label_x = x + centered(w, label_w);
    let (label_y, ground_h) = if smooth { (y + 20, 12) } else { (y + 19, 10) };
    let ground = Rect::new(label_x - 2, y + 18, label_w + 3, ground_h);
    if is_focused(view, placed) {
        canvas.round(ground, if smooth { 3 } else { 0 }, colors.select);
        color = colors.select_text;
    } else if theme.wallpaper.kind == WallpaperKind::Dither && placed.surface == Surface::Desktop {
        canvas.rect(ground, colors.desktop);
    }
    canvas.text(label_x, label_y, label, face, color);
}

pub fn progress(canvas: &mut Canvas, theme: &Theme, rect: Rect, value: f32, max: f32) {
    if is_smooth(theme) {
        return smooth::progress(canvas, theme, rect, progress_share(value, max));
    }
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
        canvas.rule(Rect::new(x, y + 1, w, 1), theme.colors.frame);
    } else {
        canvas.rect(Rect::new(x, y + 1, w, 1), theme.colors.shadow);
        canvas.rect(Rect::new(x, y + 2, w, 1), theme.colors.hilite);
    }
}

/// Missing pixels stay empty and extra ones are ignored.
pub fn bitmap(canvas: &mut Canvas, theme: &Theme, rect: Rect, width: u32, pixels: &[u32]) {
    if is_smooth(theme) {
        // The picture has square corners, so its frame does too.
        canvas.ring(rect.inset(1), 1.0, 1.0, theme.colors.frame, 1.0);
    } else {
        field(canvas, theme, rect);
    }
    canvas.bitmap(rect.inset(2), width, pixels);
}

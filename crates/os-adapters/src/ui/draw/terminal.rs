//! A terminal: light letters on a dark ground, with a block as the caret.

use os_core::Theme;
use os_core::theme::Color;
use os_core::ui::LineStyle;

use super::is_focused;
use super::shapes::{field, scroll_bar};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::layout::{Parts, Placed, TerminalPart, TerminalRow};
use crate::ui::rect::{FineRect, Rect};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

pub fn terminal(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let Parts::Terminal(part) = &placed.parts else { return };
    // The shared shapes, such as the scroll bar, in the colors of the terminal.
    let mut theme = theme.clone();
    (theme.colors.field, theme.colors.dim) = (theme.terminal.bg, theme.terminal.dim);
    theme.glass = 100;
    // Pixel letters start at the edge of their cell, so a box around them starts before it.
    let margin = if is_smooth(&theme) { 0.0 } else { 1.0 };
    ground(canvas, &theme, placed, part.fills_window);

    let colors = &theme.terminal;
    let clip = canvas.clip();
    for (row, y) in part.shown_rows() {
        let color = match row.style {
            LineStyle::Output | LineStyle::Command => colors.text,
            LineStyle::Error => colors.error,
            LineStyle::Dim => colors.dim,
        };
        // The prompt ends with a space, so no letter is cut where the color changes.
        let prompt_end = row.prompt_end.clamp(row.range.start, row.range.end);
        let split = part.x_of(row, prompt_end).floor() as i32 - 1;
        let line = Rect::new(clip.x, y - 2, clip.w, part.line_h + 2);
        let before = Rect { w: (split - clip.x).max(0), ..line };
        let after = Rect::new(split, line.y, clip.right() - split, line.h);
        if prompt_end > row.range.start {
            letters(canvas, part, row, y, colors.prompt, before.intersect(clip));
        }
        letters(canvas, part, row, y, color, after.intersect(clip));

        let start = part.selection.start.max(row.range.start);
        let end = part.selection.end.min(row.range.end);
        if start < end {
            let (left, right) = (part.x_of(row, start), part.x_of(row, end));
            let above = (part.line_h - 9) / 2;
            let place = between(left - margin, right, y - above, part.line_h);
            block(canvas, part, (row, y), place, colors.text, colors.bg);
        }
    }
    if let Some(caret) = part.caret {
        let place = between(caret.x, caret.x + caret.w, caret.y as i32, caret.h as i32);
        let row = part.shown_rows().find(|(_, y)| y - 1 == place.y);
        if !is_focused(view, placed) {
            if is_smooth(&theme) {
                canvas.ring(place, 0.0, canvas.hair(1.0), colors.prompt, 1.0);
            } else {
                canvas.edge(place, colors.prompt, colors.prompt);
            }
        } else if let Some(row) = row {
            let place = Rect { x: place.x - margin as i32, w: place.w + margin as i32, ..place };
            block(canvas, part, row, place, colors.prompt, colors.bg);
        }
    }
    if let Some(area) = &part.scroll {
        scroll_bar(canvas, &theme, area);
    }
}

fn ground(canvas: &mut Canvas, theme: &Theme, placed: &Placed, fills_window: bool) {
    let (rect, clip) = (placed.rect, placed.clip);
    if !fills_window {
        return field(canvas, theme, rect);
    }
    let radius = i32::from(theme.window_radius) - i32::from(theme.border);
    if !is_smooth(theme) || rect.bottom() < clip.bottom() || radius <= 0 {
        return canvas.rect(rect, theme.terminal.bg);
    }
    // Only the lower corners are round, so the upper ones are drawn where nothing shows.
    let before = canvas.clip();
    canvas.set_clip(rect.intersect(before));
    let taller = Rect { y: rect.y - radius, h: rect.h + radius, ..rect };
    canvas.fill_round(taller, radius as f32, Fill::solid(theme.terminal.bg));
    canvas.set_clip(before);
}

/// The whole pixels between two places in a row. Boxes that touch stay together.
fn between(left: f32, right: f32, y: i32, h: i32) -> Rect {
    let left = left.round() as i32;
    Rect::new(left, y, right.round() as i32 - left, h)
}

/// A filled box with the letters under it in another color.
fn block(
    canvas: &mut Canvas,
    part: &TerminalPart,
    (row, y): (&TerminalRow, i32),
    place: Rect,
    fill: Color,
    ink: Color,
) {
    canvas.rect(FineRect::from(place), fill);
    let clip = canvas.clip();
    letters(canvas, part, row, y, ink, place.intersect(clip));
}

/// The whole row, but only where `shown` is, so that no letter moves.
fn letters(
    canvas: &mut Canvas,
    part: &TerminalPart,
    row: &TerminalRow,
    y: i32,
    color: Color,
    shown: Rect,
) {
    let clip = canvas.clip();
    canvas.set_clip(shown);
    canvas.text(part.x, y, &part.text[row.range.clone()], part.face, color);
    canvas.set_clip(clip);
}

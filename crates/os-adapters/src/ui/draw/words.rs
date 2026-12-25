//! The words of a `Flow`: texts and links that are on more than one line.

use os_core::theme::Color;
use os_core::{TextStyle, Theme};

use super::smooth::focus_ring;
use super::{ink, is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::layout::{Fragment, Parts, Placed, Surface, text_look};
use crate::ui::rect::Rect;
use crate::ui::themes::{MIN_CONTRAST, contrast, is_smooth};
use crate::ui::view_state::ViewState;

pub fn text(
    canvas: &mut Canvas,
    theme: &Theme,
    placed: &Placed,
    pieces: &[Fragment],
    content: &str,
    style: TextStyle,
) {
    let is_dim = style == TextStyle::Dim && placed.surface == Surface::Face;
    let color = if is_dim { theme.colors.dim } else { ink(theme, placed.surface) };
    write(canvas, theme, pieces, content, style, color);
}

/// Links are underlined, so that they can be told apart without colors too.
pub fn link(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    label: &str,
    style: TextStyle,
) {
    let Parts::Fragments(pieces) = &placed.parts else { return };
    let color = link_color(theme, placed.surface);
    write(canvas, theme, pieces, label, style, color);
    let (_, scale) = text_look(theme, style);
    for Fragment { rect, .. } in pieces {
        let line = Rect::new(rect.x, rect.y + 9 * scale, rect.w, 1);
        if is_hovered(view, placed) {
            canvas.rect(line, color);
        } else {
            canvas.rule(line, color);
        }
        if is_focused(view, placed) {
            let around = Rect::new(rect.x - 2, rect.y - 2, rect.w + 4, 9 * scale + 4);
            if is_smooth(theme) {
                focus_ring(canvas, theme, around, 3.0);
            } else {
                canvas.dotted(around, color);
            }
        }
    }
}

fn write(
    canvas: &mut Canvas,
    theme: &Theme,
    pieces: &[Fragment],
    text: &str,
    style: TextStyle,
    color: Color,
) {
    let (face, scale) = text_look(theme, style);
    let clip = canvas.clip();
    let shown = pieces.iter().filter(|it| it.rect.y < clip.bottom() && it.rect.bottom() > clip.y);
    for Fragment { rect, range } in shown {
        canvas.scaled_text(rect.x, rect.y, &text[range.clone()], face, color, scale);
    }
}

/// The color of a selection, where that can be read as text.
fn link_color(theme: &Theme, surface: Surface) -> Color {
    let colors = &theme.colors;
    let ground = match surface {
        Surface::Desktop => colors.desktop,
        Surface::Face | Surface::Page => colors.face,
        Surface::MenuBar => colors.menu,
        Surface::Field => colors.field,
    };
    let is_readable = contrast(colors.select, ground) >= MIN_CONTRAST;
    if is_readable { colors.select } else { ink(theme, surface) }
}

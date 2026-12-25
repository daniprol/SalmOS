//! The slider: a thumb on a line.

use os_core::Theme;
use os_core::theme::Bevel;

use super::shapes::{field, is_flat, raised};
use super::smooth::{focus_ring, state_color};
use super::{ink, is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::layout::{Parts, Placed, SliderPart};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

pub fn slider(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let Parts::Slider(part) = &placed.parts else { return };
    if is_smooth(theme) {
        return smooth_slider(canvas, theme, view, placed, part);
    }
    let ink = ink(theme, placed.surface);
    let Rect { x, y, w, h } = part.thumb;
    let middle = Rect::new(x + w / 2 - 1, y + 4, 2, h - 8);
    if theme.bevel == Bevel::Drop {
        // A field on a field would not show, and a shadow would hang below the row.
        canvas.rect(Rect::new(part.groove.x, part.groove.y + 1, part.groove.w, 2), ink);
        canvas.rect(part.thumb, theme.colors.button);
        canvas.rect(middle, theme.colors.button_text);
    } else {
        field(canvas, theme, part.groove);
        raised(
            canvas,
            theme,
            part.thumb,
            theme.colors.button,
            false,
            i32::from(theme.radius).min(2),
        );
        if is_flat(theme) {
            canvas.rect(middle, theme.colors.button_text);
        }
    }
    if is_focused(view, placed) {
        canvas.dotted(placed.rect.inset(-2), ink);
    }
}

/// The part before the thumb is filled, as in a progress bar, and the thumb looks like a chosen
/// radio circle.
fn smooth_slider(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    part: &SliderPart,
) {
    let colors = &theme.colors;
    let is_held = view.sliding.as_ref().is_some_and(|(key, _)| Some(&*key.widget) == placed.id());
    let color = state_color(colors.select, is_hovered(view, placed), is_held);
    let line = part.groove;
    let Rect { x, y, w, h } = part.thumb;
    let thumb = Rect::new(x, y + centered(h, w), w, w);
    let radius = w as f32 / 2.0;
    let filled = Rect { w: x + w / 2 - line.x, ..line };
    canvas.fill_round(
        line,
        2.0,
        Fill::solid(if theme.line > 1 { colors.dim } else { colors.frame }),
    );
    canvas.fill_round(filled, 2.0, Fill { sheen: theme.sheen, ..Fill::solid(color) });
    canvas.fill_round(thumb, radius, Fill { sheen: theme.sheen, ..Fill::solid(color) });
    canvas.fill_round(thumb.inset(4), radius - 4.0, Fill::solid(colors.select_text));
    if theme.line > 1 {
        canvas.ring(thumb, radius, canvas.hair(f32::from(theme.line)), colors.frame, 1.0);
    }
    if is_focused(view, placed) {
        focus_ring(canvas, theme, thumb, radius);
    }
}

//! What Smooth themes draw differently: five widgets with their own shape, and how the mouse
//! and the keyboard show. Everything else is shared with the Pixel themes.

use os_core::Theme;
use os_core::theme::{Color, Glyph};

use super::{is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::{Fill, mix};
use crate::ui::font::{Face, LETTER, text_width};
use crate::ui::layout::{Parts, Placed};
use crate::ui::rect::{FineRect, Rect, centered};
use crate::ui::themes::{MIN_CONTRAST, contrast};
use crate::ui::view_state::ViewState;

/// The side of a checkbox and a radio circle.
const BOX: i32 = 12;

/// `percent` of `ink` mixed into a color: for the state of a control.
pub fn tint(color: Color, ink: Color, percent: u32) -> Color {
    Color(mix(color.0, ink.0, percent * 256 / 100))
}

/// The color of a control under the mouse, or of one that is held down: a little darker, or
/// lighter when it is dark already. That keeps the label as readable as it was.
pub fn state_color(color: Color, hovered: bool, pressed: bool) -> Color {
    let [_, r, g, b] = color.0.to_be_bytes().map(u32::from);
    let is_dark = r * 3 + g * 6 + b < 80 * 10;
    let toward = if is_dark { Color(0xff_ffff) } else { Color(0) };
    match (hovered, pressed) {
        (_, true) => tint(color, toward, 16),
        (true, false) => tint(color, toward, 7),
        (false, false) => color,
    }
}

/// `color` as text on `ground`: as it is, or as close to `ink` as it needs to be readable.
pub fn readable(color: Color, ground: Color, ink: Color) -> Color {
    let steps = [0, 25, 50, 75].map(|percent| tint(color, ink, percent));
    steps.into_iter().find(|it| contrast(*it, ground) >= MIN_CONTRAST).unwrap_or(ink)
}

/// A light patch behind a menu, row or title button under the mouse.
pub fn hover_patch(canvas: &mut Canvas, rect: Rect, radius: f32, ink: Color) {
    canvas.fill_round(rect, radius, Fill { alpha: 0.12, ..Fill::solid(ink) });
}

/// Around the widget that has the keyboard, with a small gap.
pub fn focus_ring(canvas: &mut Canvas, theme: &Theme, rect: Rect, radius: f32) {
    canvas.ring(rect.inset(-2), radius + 2.0, 1.0, theme.colors.select, 0.6);
}

/// The wider glow around an input that has the keyboard.
pub fn input_glow(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let width = 2.0;
    let around = FineRect::from(rect).inset(-width);
    canvas.ring(around, field_radius(theme) + width, width, theme.colors.select, 0.3);
}

/// Large corners would cut into the text of inputs and lists.
pub fn field_radius(theme: &Theme) -> f32 {
    f32::from(theme.radius.min(8))
}

/// The outline of an empty checkbox or circle has to be visible on white: themes with thin
/// lines use the color of dim text.
fn box_outline(canvas: &mut Canvas, theme: &Theme, rect: Rect, radius: f32, hovered: bool) {
    let width = canvas.hair(f32::from(theme.line.max(1)));
    if theme.line > 1 {
        canvas.ring(rect, radius, width, theme.colors.frame, 1.0);
    } else if hovered {
        canvas.ring(rect, radius, width, theme.colors.select, 1.0);
    } else {
        canvas.ring(rect, radius, width, theme.colors.dim, 0.6);
    }
}

/// The box of a checkbox. Its label is drawn already.
pub fn check_mark(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    checked: bool,
) {
    let colors = &theme.colors;
    let Rect { x, y, .. } = placed.rect;
    let square = Rect::new(x, y, BOX, BOX);
    let radius = f32::from(theme.radius.min(4));
    let hovered = is_hovered(view, placed);
    if checked {
        let color = state_color(colors.select, hovered, false);
        let sheen = theme.sheen.saturating_mul(2);
        canvas.fill_round(square, radius, Fill { sheen, ..Fill::solid(color) });
        canvas.mark(x as f32 + 2.5, y as f32 + 2.4, Glyph::Tick, colors.select_text);
    } else {
        canvas.fill_round(square, radius, Fill::solid(colors.field));
    }
    if !checked || theme.line > 1 {
        box_outline(canvas, theme, square, radius, hovered);
    }
    if is_focused(view, placed) {
        focus_ring(canvas, theme, square, radius);
    }
}

pub fn radio(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    options: &[String],
    selected: usize,
    ink: Color,
) {
    let Parts::Options(boxes) = &placed.parts else { return };
    let colors = &theme.colors;
    let radius = BOX as f32 / 2.0;
    for (index, (rect, label)) in boxes.iter().zip(options).enumerate() {
        let circle = Rect::new(rect.x, rect.y, BOX, BOX);
        let on = index == selected;
        canvas.fill_round(
            circle,
            radius,
            Fill::solid(if on { colors.select } else { colors.field }),
        );
        if !on || theme.line > 1 {
            let hovered = is_hovered(view, placed) && view.hovered_item == Some(index);
            box_outline(canvas, theme, circle, radius, hovered);
        }
        if on {
            let dot = FineRect::from(circle).inset(3.5);
            canvas.fill_round(dot, 2.5, Fill::solid(colors.select_text));
            if is_focused(view, placed) {
                focus_ring(canvas, theme, circle, radius);
            }
        }
        canvas.text(rect.x + 17, rect.y + 2, label, theme.body_font.into(), ink);
    }
}

/// `share` goes from 0 to 1.
pub fn progress(canvas: &mut Canvas, theme: &Theme, rect: Rect, share: f32) {
    let colors = &theme.colors;
    let line = Rect::new(rect.x, rect.y + 3, rect.w, 6);
    let track = line.inset(-1);
    let filled = FineRect { w: rect.w as f32 * share, ..line.into() };
    if theme.line > 1 {
        canvas.fill_round(track, 4.0, Fill::solid(colors.field));
    } else {
        canvas.fill_round(line, 3.0, Fill::solid(colors.frame));
    }
    canvas.fill_round(filled, 3.0, Fill { sheen: theme.sheen, ..Fill::solid(colors.select) });
    if theme.line > 1 {
        canvas.ring(track, 4.0, canvas.hair(f32::from(theme.line)), colors.frame, 1.0);
    }
}

/// One rounded bar with the selected page highlighted.
pub fn tabs(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    labels: &[String],
    selected: usize,
) {
    let Parts::Options(boxes) = &placed.parts else { return };
    let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else { return };
    let colors = &theme.colors;
    let bar = Rect::new(first.x - 2, first.y, last.right() - first.x + 4, first.h);
    let radius = f32::from(theme.radius).min(bar.h as f32 / 2.0);
    if theme.line > 1 {
        canvas.fill_round(bar, radius, Fill::solid(colors.button));
        canvas.ring(bar, radius, canvas.hair(f32::from(theme.line)), colors.frame, 1.0);
    } else {
        canvas.fill_round(bar, radius, Fill { alpha: 0.55, ..Fill::solid(colors.frame) });
    }
    let radius = (radius - 2.0).max(2.0);
    let face = Face::from(theme.control_font);
    for (index, (tab, label)) in boxes.iter().zip(labels).enumerate() {
        let segment = Rect::new(tab.x, tab.y + 2, tab.w, tab.h - 4);
        let mut ink = if theme.line > 1 { colors.button_text } else { colors.text };
        if index == selected {
            let fill = Fill { sheen: theme.sheen, ..Fill::solid(colors.select) };
            canvas.fill_round(segment, radius, fill);
            ink = colors.select_text;
            if is_focused(view, placed) {
                focus_ring(canvas, theme, segment, radius);
            }
        } else if is_hovered(view, placed) && view.hovered_item == Some(index) {
            hover_patch(canvas, segment, radius, ink);
        }
        let x = tab.x + centered(tab.w, text_width(face, label));
        canvas.text(x, tab.y + centered(tab.h, LETTER), label, face, ink);
    }
}

/// A frame with its label above.
pub fn group(canvas: &mut Canvas, theme: &Theme, placed: &Placed, label: &str, ink: Color) {
    let Rect { x, y, w, h } = placed.rect;
    canvas.text(x + 1, y, label, theme.control_font.into(), ink);
    let frame = Rect::new(x, y + 13, w, h - 13);
    let width = canvas.hair(f32::from(theme.line.max(1)));
    canvas.ring(frame, field_radius(theme), width, theme.colors.frame, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Themes;
    use crate::ui::themes::is_smooth;

    #[test]
    fn colored_labels_are_readable_in_every_smooth_theme() {
        for theme in Themes::built_in().all().iter().filter(|theme| is_smooth(theme)) {
            let colors = &theme.colors;
            for (ground, ink) in [(colors.button, colors.button_text), (colors.face, colors.text)] {
                let color = readable(colors.select, ground, ink);
                assert!(contrast(color, ground) >= MIN_CONTRAST, "{}: {color:?}", theme.id);
            }
        }
        let (blue, white, black) = (Color(0x00_00c0), Color(0xff_ffff), Color(0));
        assert_eq!(readable(blue, white, black), blue, "a good color stays");
    }

    #[test]
    fn labels_stay_readable_on_controls_that_are_hovered_or_held_down() {
        for theme in Themes::built_in().all().iter().filter(|theme| is_smooth(theme)) {
            let colors = &theme.colors;
            for (fill, ink) in
                [(colors.button, colors.button_text), (colors.select, colors.select_text)]
            {
                for pressed in [false, true] {
                    let contrast = contrast(state_color(fill, true, pressed), ink);
                    assert!(contrast >= 4.5, "{} {fill:?}: {contrast}", theme.id);
                }
            }
        }
    }
}

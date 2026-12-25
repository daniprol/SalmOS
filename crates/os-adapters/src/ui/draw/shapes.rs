//! The boxes that all widgets are built from. The theme's bevel decides how they look.

use os_core::Theme;
use os_core::theme::{Bevel, Color, Glyph};

use super::smooth::field_radius;
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::icons::MARK_SIZE;
use crate::ui::layout::ScrollArea;
use crate::ui::rect::{FineRect, Rect, centered};
use crate::ui::themes::is_smooth;

/// A raised box, such as a button or a window frame. A `pressed` one is lit from below.
pub fn raised(
    canvas: &mut Canvas,
    theme: &Theme,
    rect: Rect,
    fill: Color,
    pressed: bool,
    radius: i32,
) {
    let colors = &theme.colors;
    if is_smooth(theme) {
        let alpha = if theme.glass < 100 && fill == colors.button { 0.72 } else { 1.0 };
        let sheen = if pressed { 0 } else { theme.sheen };
        let fill = Fill { alpha, sheen, ..Fill::solid(fill) };
        return smooth_box(canvas, theme, rect, fill, pressed, radius);
    }
    let Rect { x, y, w, h } = rect;
    let inner_radius = (radius - 1).max(0);
    let (top_left, bottom_right) =
        if pressed { (colors.shadow, colors.hilite) } else { (colors.hilite, colors.shadow) };
    match theme.bevel {
        Bevel::Flat => outlined(canvas, theme, rect, fill, colors.frame, radius),
        Bevel::Thick => {
            canvas.rect(rect, fill);
            let outer = if pressed { colors.hilite } else { colors.dark };
            canvas.edge(rect, top_left, outer);
            if pressed {
                canvas.edge(rect.inset(1), colors.dark, colors.light);
            } else {
                canvas.edge(rect.inset(1), colors.light, colors.shadow);
            }
        }
        Bevel::Boxed => {
            canvas.round(rect, radius, colors.dark);
            canvas.round(rect.inset(1), inner_radius, fill);
            let corner = i32::from(radius > 1);
            let ring = Rect::new(x + 1 + corner, y + 1, w - 2 - corner * 2, h - 2);
            canvas.edge(ring, top_left, bottom_right);
        }
        Bevel::Drop => {
            if !pressed {
                canvas.rect(Rect::new(x + 2, y + 2, w, h), colors.dark);
            }
            canvas.rect(rect, fill);
        }
    }
}

/// A box with an outline. With the `Drop` bevel it has a hard shadow, which a pressed one covers.
fn smooth_box(
    canvas: &mut Canvas,
    theme: &Theme,
    rect: Rect,
    fill: Fill,
    pressed: bool,
    radius: i32,
) {
    if theme.bevel == Bevel::Drop && !pressed {
        let below = Rect { x: rect.x + 2, y: rect.y + 2, ..rect };
        canvas.round(below, radius, theme.colors.dark);
    }
    canvas.fill_round(rect, radius as f32, fill);
    if theme.line > 0 {
        let width = canvas.hair(f32::from(theme.line));
        canvas.ring(rect, radius as f32, width, theme.colors.frame, 1.0);
    }
}

/// The flat bevel: a fill and an outline.
pub fn outlined(
    canvas: &mut Canvas,
    theme: &Theme,
    rect: Rect,
    fill: Color,
    line: Color,
    radius: i32,
) {
    canvas.round(rect, radius, line);
    canvas.round(rect.inset(i32::from(theme.line)), (radius - 1).max(0), fill);
}

/// A sunken area for content: inputs, lists, tables and scrolling parts.
pub fn field(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    if is_smooth(theme) {
        let radius = field_radius(theme);
        let alpha = if theme.glass < 100 { 0.72 } else { 1.0 };
        canvas.fill_round(rect, radius, Fill { alpha, ..Fill::solid(theme.colors.field) });
        field_outline(canvas, theme, rect, theme.colors.frame);
    } else if theme.bevel == Bevel::Drop {
        canvas.rect(rect, theme.colors.field);
    } else {
        let radius = i32::from(theme.radius).min(2);
        raised(canvas, theme, rect, theme.colors.field, true, radius);
    }
}

/// The outline of a field in a Smooth theme: another color shows that the field is in use.
pub fn field_outline(canvas: &mut Canvas, theme: &Theme, rect: Rect, color: Color) {
    if theme.line > 0 {
        canvas.ring(rect, field_radius(theme), canvas.hair(f32::from(theme.line)), color, 1.0);
    }
}

/// A frame around a group of controls.
pub fn panel(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    if is_flat(theme) {
        canvas.rect(rect, theme.colors.frame);
        canvas.rect(rect.inset(1), theme.colors.face);
    } else {
        raised(canvas, theme, rect, theme.colors.face, false, 0);
    }
}

/// True when the theme has no light and shadow.
pub fn is_flat(theme: &Theme) -> bool {
    matches!(theme.bevel, Bevel::Flat | Bevel::Drop)
}

/// A mark in the middle of a box.
pub fn mark_in(canvas: &mut Canvas, rect: Rect, glyph: Glyph, color: Color) {
    let (x, y) = (rect.x + centered(rect.w, MARK_SIZE), rect.y + centered(rect.h, MARK_SIZE));
    canvas.mark(x as f32, y as f32, glyph, color);
}

pub fn scroll_bar(canvas: &mut Canvas, theme: &Theme, area: &ScrollArea) {
    let colors = &theme.colors;
    if is_smooth(theme) {
        if area.max > 0 {
            let thumb = FineRect::from(area.thumb).inset(2.5);
            let radius = thumb.w / 2.0;
            canvas.fill_round(thumb, radius, Fill { alpha: 0.5, ..Fill::solid(colors.dim) });
        }
        return;
    }
    if theme.scrollbar.dither {
        canvas.dither(area.bar, colors.field, colors.shadow);
    } else {
        canvas.rect(area.bar, colors.light);
    }
    if let Some((up, down)) = area.arrows {
        for (rect, glyph) in [(up, Glyph::Up), (down, Glyph::Down)] {
            raised(canvas, theme, rect, colors.button, false, 0);
            mark_in(canvas, rect, glyph, colors.button_text);
        }
    }
    raised(canvas, theme, area.thumb, colors.button, false, 0);
}

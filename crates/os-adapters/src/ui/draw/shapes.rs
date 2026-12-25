//! The boxes that all widgets are built from. The theme's bevel decides how they look.

use os_core::Theme;
use os_core::theme::{Bevel, Color, Glyph};

use crate::ui::canvas::Canvas;
use crate::ui::icons::{MARK_SIZE, mark};
use crate::ui::layout::ScrollArea;
use crate::ui::rect::{Rect, centered};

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
    if theme.bevel == Bevel::Drop {
        canvas.rect(rect, theme.colors.field);
    } else {
        let radius = i32::from(theme.radius).min(2);
        raised(canvas, theme, rect, theme.colors.field, true, radius);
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
    canvas.picture(x, y, mark(glyph), |ch| (ch == '#').then_some(color));
}

pub fn scroll_bar(canvas: &mut Canvas, theme: &Theme, area: &ScrollArea) {
    let colors = &theme.colors;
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
    let thumb = area.thumb;
    if theme.bevel == Bevel::Flat && !theme.scrollbar.arrows {
        let slim = Rect::new(thumb.x + 1, thumb.y, thumb.w - 2, thumb.h);
        canvas.round(slim, i32::from(theme.radius).min(2), colors.dim);
    } else {
        raised(canvas, theme, thumb, colors.button, false, 0);
    }
}

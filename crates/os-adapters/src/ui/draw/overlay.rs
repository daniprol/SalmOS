//! What is drawn above everything else.

use os_core::Theme;
use os_core::UiNode;
use os_core::theme::{Bevel, SoftShadow};

use super::shapes::raised;
use super::smooth::hover_patch;
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::LETTER;
use crate::ui::layout::{Parts, Placed, Popup, Tooltip};
use crate::ui::rect::{FineRect, Rect, centered};
use crate::ui::themes::is_smooth;

/// The items of an open menu or select.
pub fn popup(canvas: &mut Canvas, theme: &Theme, popup: &Popup) {
    floating_box(canvas, theme, popup.rect);
    if is_smooth(theme) {
        smooth_popup(canvas, theme, popup);
    } else {
        pixel_popup(canvas, theme, popup);
    }
}

/// What the button under the mouse does. Solid, because the letters are small.
pub fn tooltip(canvas: &mut Canvas, theme: &Theme, tooltip: &Tooltip) {
    let (colors, rect) = (&theme.colors, tooltip.rect);
    if is_smooth(theme) {
        let radius = f32::from(theme.radius.min(5));
        canvas.soft_shadow(
            rect,
            radius as i32,
            colors.dark,
            SoftShadow { blur: 6, y: 2, opacity: 30 },
        );
        canvas.fill_round(rect, radius, Fill::solid(colors.menu));
        canvas.ring(rect, radius, canvas.hair(f32::from(theme.line.max(1))), colors.frame, 1.0);
    } else {
        canvas.rect(rect, colors.menu_text);
        canvas.rect(rect.inset(1), colors.menu);
    }
    let text_y = rect.y + centered(rect.h, LETTER);
    canvas.text(rect.x + 5, text_y, &tooltip.text, theme.body_font.into(), colors.menu_text);
}

/// The ground of something that floats above the desktop.
pub fn floating_box(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let colors = &theme.colors;
    let shadow = Rect { x: rect.x + 2, y: rect.y + 2, ..rect };
    if is_smooth(theme) {
        let radius = theme.window_radius.min(8);
        canvas.soft_shadow(rect, i32::from(radius), colors.dark, theme.soft_shadow);
        if theme.shadow > 0 {
            canvas.round(shadow, radius.into(), colors.dark);
        }
        // More solid than windows, because it has to be read at a glance.
        let glass = theme.glass.saturating_add(20).min(100);
        let radius = f32::from(radius);
        canvas.fill_round(rect, radius, Fill { glass, ..Fill::solid(colors.menu) });
        let width = canvas.hair(f32::from(theme.line.max(1)));
        canvas.ring(rect, radius, width, colors.frame, 1.0);
        return;
    }
    if theme.shadow > 0 || theme.bevel == Bevel::Flat {
        canvas.rect(shadow, colors.dark);
    }
    if theme.bevel == Bevel::Drop {
        canvas.rect(rect, colors.menu);
        canvas.edge(rect.inset(1), colors.menu_text, colors.menu_text);
    } else {
        raised(canvas, theme, rect, colors.menu, false, 0);
    }
}

fn pixel_popup(canvas: &mut Canvas, theme: &Theme, popup: &Popup) {
    let colors = &theme.colors;
    for (index, item) in popup.items.iter().enumerate() {
        let Rect { x, y, w, h } = item.rect;
        if item.is_divider() {
            canvas.rect(Rect::new(x + 3, y + (h >> 1), w - 6, 1), colors.menu_text);
            continue;
        }
        let mut color = colors.menu_text;
        if popup.highlighted == Some(index) {
            canvas.rect(Rect::new(x + 2, y, w - 4, h), colors.select);
            color = colors.select_text;
        }
        let text_y = y + centered(h, LETTER);
        canvas.text(x + 8, text_y, &item.label, theme.control_font.into(), color);
    }
}

fn smooth_popup(canvas: &mut Canvas, theme: &Theme, popup: &Popup) {
    let colors = &theme.colors;
    for (index, item) in popup.items.iter().enumerate() {
        let Rect { x, y, w, h } = item.rect;
        if item.is_divider() {
            canvas.rule(Rect::new(x + 8, y + (h >> 1), w - 16, 1), colors.frame);
            continue;
        }
        let mut color = colors.menu_text;
        if popup.highlighted == Some(index) {
            let row = Rect::new(x + 3, y, w - 6, h);
            let radius = i32::from(theme.radius.min(5));
            if popup.is_pointed {
                hover_patch(canvas, row, radius as f32, colors.select);
            } else {
                canvas.round(row, radius, colors.select);
                color = colors.select_text;
            }
        }
        let text_y = y + centered(h, LETTER);
        canvas.text(x + 9, text_y, &item.label, theme.body_font.into(), color);
    }
}

/// The diagonal stripes that only the real permission question has. They cover the separator
/// that is its first child.
pub fn hazard_band(canvas: &mut Canvas, theme: &Theme, question: &[Placed]) {
    let Some(frame) = question.first() else { return };
    let Parts::Window(part) = &frame.parts else { return };
    let Some(top) = question.iter().find(|placed| matches!(&*placed.node, UiNode::Separator))
    else {
        return;
    };
    let border = canvas.hair(f32::from(theme.border));
    let inside = FineRect::from(part.body).inset(border);
    let h = if is_smooth(theme) { 7.0 } else { 9.0 };
    canvas.set_clip(frame.clip);
    let band = FineRect { y: top.clip.y as f32, h, ..inside };
    canvas.stripes(band, theme.colors.warn, theme.colors.warn_text);
}

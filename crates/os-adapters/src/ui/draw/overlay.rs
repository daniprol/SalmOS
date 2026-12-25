//! What is drawn above everything else.

use os_core::Theme;
use os_core::UiNode;
use os_core::theme::Bevel;

use super::shapes::raised;
use crate::ui::canvas::Canvas;
use crate::ui::font::LETTER;
use crate::ui::layout::{Parts, Placed, Popup};
use crate::ui::rect::{Rect, centered};

const BAND_H: i32 = 9;

/// The items of an open menu or select.
pub fn popup(canvas: &mut Canvas, theme: &Theme, popup: &Popup) {
    let colors = &theme.colors;
    let rect = popup.rect;
    if theme.shadow > 0 || theme.bevel == Bevel::Flat {
        canvas.rect(Rect { x: rect.x + 2, y: rect.y + 2, ..rect }, colors.dark);
    }
    if theme.bevel == Bevel::Drop {
        canvas.rect(rect, colors.menu);
        canvas.edge(rect.inset(1), colors.menu_text, colors.menu_text);
    } else {
        raised(canvas, theme, rect, colors.menu, false, 0);
    }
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

/// The diagonal stripes that only the real permission question has. They cover the separator
/// that is its first child.
pub fn hazard_band(canvas: &mut Canvas, theme: &Theme, question: &[Placed]) {
    let Some(frame) = question.first() else { return };
    let Parts::Window(part) = &frame.parts else { return };
    let Some(top) = question.iter().find(|placed| matches!(&*placed.node, UiNode::Separator))
    else {
        return;
    };
    let border = i32::from(theme.border);
    let left = part.body.x + border;
    let y = top.clip.y;
    canvas.set_clip(frame.clip);
    for j in 0..BAND_H {
        for i in 0..part.body.w - border * 2 {
            let color = if (i + j) % 12 < 6 { theme.colors.warn } else { theme.colors.warn_text };
            canvas.set(left + i, y + j, color);
        }
    }
}

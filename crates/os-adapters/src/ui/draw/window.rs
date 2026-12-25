//! Window frames and title bars.

use os_core::Theme;
use os_core::theme::{Frame, TitleButtons, TitleFill};

use super::shapes::{mark_in, raised, scroll_bar};
use crate::ui::canvas::Canvas;
use crate::ui::font::LETTER;
use crate::ui::layout::{Parts, Placed, WindowPart};
use crate::ui::rect::{Rect, centered};

/// Everything of a window except its content. The `active` one has the keyboard.
pub fn window(canvas: &mut Canvas, theme: &Theme, placed: &Placed, active: bool) {
    let Parts::Window(part) = &placed.parts else { return };
    let title_ground = if active { theme.colors.title } else { theme.colors.title_off };
    if let Some(tab) = part.tab {
        // The lower edge is hidden behind the body.
        let Rect { x, y, w, h } = tab;
        canvas.rect(tab, theme.colors.dark);
        canvas.rect(Rect::new(x + 1, y + 1, w - 2, h - 1), theme.colors.hilite);
        canvas.rect(Rect::new(x + 2, y + 2, w - 3, h - 2), title_ground);
        title_bar(canvas, theme, part, active);
        raised(canvas, theme, part.body, theme.colors.face, false, 0);
    } else {
        frame(canvas, theme, part);
        title_bar(canvas, theme, part, active);
    }
    if let Some(area) = &part.scroll {
        scroll_bar(canvas, theme, area);
    }
}

fn frame(canvas: &mut Canvas, theme: &Theme, part: &WindowPart) {
    let colors = &theme.colors;
    let rect = part.body;
    let (border, shadow) = (i32::from(theme.border), i32::from(theme.shadow));
    let radius = i32::from(theme.window_radius);
    if shadow > 0 {
        let below = Rect { x: rect.x + shadow, y: rect.y + shadow, ..rect };
        canvas.round(below, radius, colors.dark);
    }
    if theme.frame == Frame::Raised {
        raised(canvas, theme, rect, colors.face, false, 0);
        return;
    }
    canvas.round(rect, radius, colors.frame);
    if theme.frame == Frame::Double {
        canvas.rect(rect.inset(1), colors.light);
        canvas.rect(rect.inset(border - 1), colors.frame);
    }
    let inside = rect.inset(border);
    canvas.round(inside, (radius - 1).max(0), colors.face);
    canvas.rect(Rect::new(inside.x, part.title_bar.bottom(), inside.w, 1), colors.frame);
}

fn title_bar(canvas: &mut Canvas, theme: &Theme, part: &WindowPart, active: bool) {
    let colors = &theme.colors;
    let (ground, ink) = if active {
        (colors.title, colors.title_text)
    } else {
        (colors.title_off, colors.title_off_text)
    };
    let bar = part.title_bar;
    canvas.round_top(bar, (i32::from(theme.window_radius) - 1).max(0), ground);

    if theme.title.fill == TitleFill::Stripes {
        if active {
            let margin = i32::from(theme.title.center);
            let (left, right) = part.between_buttons;
            for y in (3..bar.h - 3).step_by(2) {
                let stripe = Rect::new(left + margin, bar.y + y, right - left - margin * 2, 1);
                canvas.rect(stripe, colors.title_alt);
            }
        }
        let behind_title = Rect::new(part.title_x - 4, bar.y + 1, part.title_w + 7, bar.h - 2);
        canvas.rect(behind_title, ground);
    }
    let text_y = bar.y + centered(bar.h, LETTER);
    canvas.text(part.title_x, text_y, &part.title, theme.title_font.into(), ink);

    for button in &part.buttons {
        let mut mark_color = ink;
        match theme.title.buttons {
            TitleButtons::Raised => {
                let radius = i32::from(theme.radius).min(1);
                raised(canvas, theme, button.face, colors.button, false, radius);
                mark_color = colors.button_text;
            }
            TitleButtons::Outline => {
                canvas.rect(button.face.inset(-1), ground);
                canvas.rect(button.face, ink);
                canvas.rect(button.face.inset(1), ground);
            }
            TitleButtons::Plain | TitleButtons::Dots => {}
        }
        mark_in(canvas, button.face, button.glyph, mark_color);
    }
}

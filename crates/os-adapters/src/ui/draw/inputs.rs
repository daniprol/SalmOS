//! Inputs, selects and menus.

use os_core::theme::{Bevel, Color, Glyph};
use os_core::{Theme, UiNode};

use super::shapes::{field, field_outline, mark_in, outlined, raised, scroll_bar};
use super::smooth::{hover_patch, input_glow};
use super::{ink, is_focused, is_hovered, taskbar};
use crate::ui::canvas::Canvas;
use crate::ui::font::{LETTER, shorten};
use crate::ui::layout::{Parts, Placed, TextArea};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

pub fn input(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    placeholder: &str,
) {
    let (Parts::TextArea(area), UiNode::Input { plain, .. }) = (&placed.parts, &*placed.node)
    else {
        return;
    };
    if !plain {
        text_field(canvas, theme, view, placed, placed.rect);
    }
    let color = if *plain { ink(theme, placed.surface) } else { theme.colors.field_text };
    text_area(canvas, theme, area, placeholder, color);
    if let Some(scroll) = &area.scroll {
        scroll_bar(canvas, theme, scroll);
    }
}

/// The sunken box of an input. Smooth themes light it up while a person types in it.
fn text_field(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, rect: Rect) {
    let has_keyboard = is_smooth(theme) && is_focused(view, placed);
    if has_keyboard {
        input_glow(canvas, theme, rect);
    }
    field(canvas, theme, rect);
    if has_keyboard {
        field_outline(canvas, theme, rect, theme.colors.select);
    }
}

/// The text of an input with its selection and caret, or the hint when there is no text.
fn text_area(canvas: &mut Canvas, theme: &Theme, area: &TextArea, hint: &str, ink: Color) {
    let colors = &theme.colors;
    let clip = canvas.clip();
    let shown = area.view.intersect(clip);
    canvas.set_clip(shown);
    if area.text.is_empty() {
        // Dim text is only readable on the window's face. In text mode the field is far from it.
        let on_other_color = theme.bevel == Bevel::Drop && !is_smooth(theme);
        let color = if on_other_color && ink == colors.field_text { ink } else { colors.dim };
        let hint = shorten(area.face, hint, (area.view.right() - area.x) / area.scale);
        canvas.scaled_text(area.x, area.y, &hint, area.face, color, area.scale);
    }
    let visible = area.view.y - area.line_h..area.view.bottom();
    let rows = area.lines.iter().zip(0..).map(|(line, row)| (line, area.y + row * area.line_h));
    for (line, y) in rows.filter(|(_, y)| visible.contains(y)) {
        let text = &area.text[line.clone()];
        canvas.scaled_text(area.x, y, text, area.face, ink, area.scale);
        let start = area.selection.start.max(line.start);
        let end = area.selection.end.min(line.end);
        if start < end {
            // The whole line again, but only where it is selected, so that no letter moves.
            let x_at = |at: usize| area.x + area.length(&area.text[line.start..at]);
            let above = (area.line_h - 9 * area.scale) / 2;
            let left = x_at(start) - 1;
            let ground = Rect::new(left, y - above, x_at(end) - left, area.line_h);
            canvas.set_clip(ground.intersect(shown));
            canvas.rect(ground, colors.select);
            canvas.scaled_text(area.x, y, text, area.face, colors.select_text, area.scale);
            canvas.set_clip(shown);
        }
    }
    if let Some(caret) = area.caret {
        canvas.rule(caret, ink);
    }
    canvas.set_clip(clip);
}

pub fn select(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, chosen: &str) {
    let colors = &theme.colors;
    let rect = placed.rect;
    let Rect { x, y, w, h } = rect;
    let arrow = Rect::new(x + w - h + 2, y + 2, h - 4, h - 4);
    let (smooth, hovered) = (is_smooth(theme), is_hovered(view, placed));
    let mut arrow_color = colors.button_text;
    if smooth {
        text_field(canvas, theme, view, placed, rect);
        if hovered {
            field_outline(canvas, theme, rect, colors.select);
        }
        arrow_color = colors.field_text;
    } else if theme.bevel == Bevel::Flat {
        let line = if hovered { colors.select } else { colors.frame };
        outlined(canvas, theme, rect, colors.field, line, i32::from(theme.radius));
        arrow_color = colors.field_text;
    } else {
        field(canvas, theme, rect);
        raised(canvas, theme, arrow, colors.button, false, 0);
    }
    let (face, indent) = (theme.control_font.into(), if smooth { 7 } else { 6 });
    canvas.text(x + indent, y + centered(h, LETTER), chosen, face, colors.field_text);
    mark_in(canvas, arrow, Glyph::Down, arrow_color);
    if is_focused(view, placed) && !smooth {
        canvas.dotted(Rect::new(x + 3, y + 3, w - h - 2, h - 6), colors.field_text);
    }
}

pub fn menu(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, label: &str) {
    if taskbar::is_start_menu(placed) {
        return taskbar::start_menu(canvas, theme, view, placed, label);
    }
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    let mut color = colors.menu_text;
    let is_open = placed.id().is_some_and(|id| view.is_open(placed.window, id));
    let patch = Rect::new(x, y + 2, w, h - 5);
    if is_open {
        if is_smooth(theme) {
            canvas.round(patch, 5, colors.select);
        } else {
            canvas.rect(Rect::new(x, y, w, h - 1), colors.select);
        }
        color = colors.select_text;
    } else if is_smooth(theme) && is_hovered(view, placed) {
        hover_patch(canvas, patch, 5.0, colors.menu_text);
    }
    canvas.text(x + 6, y + centered(h, LETTER), label, theme.control_font.into(), color);
}

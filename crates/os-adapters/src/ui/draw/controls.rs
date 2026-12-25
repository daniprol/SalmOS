//! Widgets that a person uses.

use os_core::theme::{Bevel, Glyph, Primary};
use os_core::{ButtonKind, Theme};

use super::ink;
use super::shapes::{field, is_flat, mark_in, outlined, raised, scroll_bar};
use crate::ui::canvas::Canvas;
use crate::ui::font::{Face, LETTER, LINE, shorten, text_width};
use crate::ui::icons::{MARK_SIZE, mark, spark};
use crate::ui::layout::{Parts, Placed, TextArea, magic_bar_cap};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::ViewState;

pub fn is_focused(view: &ViewState, placed: &Placed) -> bool {
    placed.id().is_some_and(|id| view.is_focused(placed.window, id))
}

fn is_hovered(view: &ViewState, placed: &Placed) -> bool {
    placed.id().is_some_and(|id| view.is_hovered(placed.window, id))
}

pub fn button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    label: &str,
    kind: ButtonKind,
    disabled: bool,
) {
    let colors = &theme.colors;
    let mut rect = placed.rect;
    let (mut fill, mut color) = (colors.button, colors.button_text);
    match kind {
        ButtonKind::Ghost => return ghost_button(canvas, theme, placed, label),
        ButtonKind::Fix => return fix_button(canvas, theme, rect, label),
        ButtonKind::Primary => match theme.primary {
            Primary::Outline => canvas.rect(rect.inset(-1), colors.frame),
            Primary::Fill => (fill, color) = (colors.select, colors.select_text),
            Primary::Ring => {
                canvas.round(rect, 4, colors.frame);
                canvas.round(rect.inset(2), 3, colors.face);
                rect = rect.inset(3);
            }
        },
        ButtonKind::Normal => {}
    }
    if disabled {
        (fill, color) = (colors.button, colors.dim);
    }
    let pressed = !disabled && placed.id().is_some_and(|id| view.is_pressed(placed.window, id));
    if pressed && is_flat(theme) {
        (fill, color) = (color, fill);
    }
    let radius = i32::from(theme.radius);
    if theme.bevel == Bevel::Flat && !disabled && is_hovered(view, placed) {
        outlined(canvas, theme, rect, fill, colors.select, radius);
    } else {
        raised(canvas, theme, rect, fill, pressed, radius);
    }
    let moved = i32::from(pressed && theme.bevel != Bevel::Flat);
    let face = Face::from(theme.control_font);
    let label = shorten(face, label, rect.w - 4);
    let x = rect.x + centered(rect.w + 1, text_width(face, &label)) + moved;
    canvas.text(x, rect.y + centered(rect.h, LETTER) + moved, &label, face, color);
    if is_focused(view, placed) {
        let Rect { x, y, w, h } = rect;
        canvas.dotted(Rect::new(x + 4, y + 3, w - 8, h - 6), color);
    }
}

/// A suggestion from the agent. The key at its end accepts it.
fn ghost_button(canvas: &mut Canvas, theme: &Theme, placed: &Placed, label: &str) {
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    let text_y = y + centered(h, LETTER);
    canvas.dotted(placed.rect, colors.agent);
    canvas.text(x + 7, text_y, label, theme.control_font.into(), ink(theme, placed.surface));
    let cap = Rect::new(x + w - 25, y + centered(h, 10), 20, 10);
    canvas.rect(cap, colors.agent);
    canvas.text(cap.x + 2, text_y, "Tab", Face::Thin, colors.agent_text);
}

fn fix_button(canvas: &mut Canvas, theme: &Theme, rect: Rect, label: &str) {
    let colors = &theme.colors;
    canvas.rect(rect, colors.warn_text);
    canvas.rect(rect.inset(1), colors.warn);
    canvas.text(rect.x + 6, rect.y + 3, label, theme.control_font.into(), colors.warn_text);
}

pub fn input(canvas: &mut Canvas, theme: &Theme, placed: &Placed, placeholder: &str) {
    let Parts::TextArea(area) = &placed.parts else { return };
    field(canvas, theme, placed.rect);
    text_area(canvas, theme, area, placeholder);
    if let Some(scroll) = &area.scroll {
        scroll_bar(canvas, theme, scroll);
    }
}

/// The text of an input with its selection and caret, or the hint when there is no text.
fn text_area(canvas: &mut Canvas, theme: &Theme, area: &TextArea, hint: &str) {
    let colors = &theme.colors;
    let clip = canvas.clip();
    canvas.set_clip(area.view.intersect(clip));
    if area.text.is_empty() {
        // Dim text is only readable on the window's face, which can be far from the field.
        let color = if theme.bevel == Bevel::Drop { colors.field_text } else { colors.dim };
        canvas.text(area.x, area.y, hint, area.face, color);
    }
    let visible = area.view.y - LINE..area.view.bottom();
    let rows = area.lines.iter().zip(0..).map(|(line, row)| (line, area.y + row * LINE));
    for (line, y) in rows.filter(|(_, y)| visible.contains(y)) {
        canvas.text(area.x, y, &area.text[line.clone()], area.face, colors.field_text);
        let start = area.selection.start.max(line.start);
        let end = area.selection.end.min(line.end);
        if start < end {
            let x = area.x + text_width(area.face, &area.text[line.start..start]);
            let selected = &area.text[start..end];
            let w = text_width(area.face, selected);
            canvas.rect(Rect::new(x - 1, y - 1, w + 1, LINE), colors.select);
            canvas.text(x, y, selected, area.face, colors.select_text);
        }
    }
    if let Some(caret) = area.caret {
        canvas.rect(caret, colors.field_text);
    }
    canvas.set_clip(clip);
}

pub fn magic_bar(canvas: &mut Canvas, theme: &Theme, placed: &Placed, hint: &str, busy: bool) {
    let Parts::TextArea(area) = &placed.parts else { return };
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    canvas.rect(placed.rect, colors.face);
    canvas.rect(Rect::new(x, y, w, 2), colors.agent);
    let star_y = y + 1 + centered(h, MARK_SIZE);
    canvas.picture(x + 5, star_y, spark(), |ch| (ch == '#').then_some(colors.agent));

    let field_h = h - 7;
    field(canvas, theme, Rect::new(x + 16, y + 5, w - 20, field_h));
    text_area(canvas, theme, area, hint);

    let cap = magic_bar_cap(busy);
    let cap_w = text_width(Face::Thin, cap) + 7;
    let cap_x = x + w - 7 - cap_w;
    canvas.rect(Rect::new(cap_x, y + 5 + centered(field_h, 10), cap_w, 10), colors.agent);
    let cap_y = y + 5 + centered(field_h, LETTER);
    canvas.text(cap_x + 4, cap_y, cap, Face::Thin, colors.agent_text);
}

pub fn checkbox(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    label: &str,
    checked: bool,
) {
    let Rect { x, y, w, h } = placed.rect;
    field(canvas, theme, Rect::new(x, y, 12, 12));
    if checked {
        let lift = i32::from(theme.check == Glyph::Tick);
        let field_ink = theme.colors.field_text;
        let rows = mark(theme.check);
        canvas.picture(x + 3, y + 3 - lift, rows, |ch| (ch == '#').then_some(field_ink));
    }
    let color = ink(theme, placed.surface);
    canvas.text(x + 17, y + 2, label, theme.control_font.into(), color);
    if is_focused(view, placed) {
        canvas.dotted(Rect::new(x + 14, y, w - 13, h), color);
    }
}

pub fn radio(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    options: &[String],
    selected: usize,
) {
    let Parts::Options(boxes) = &placed.parts else { return };
    let colors = &theme.colors;
    let ring = match theme.bevel {
        Bevel::Thick => colors.shadow,
        Bevel::Drop => colors.field,
        Bevel::Flat | Bevel::Boxed => colors.frame,
    };
    let color = ink(theme, placed.surface);
    for (index, (rect, label)) in boxes.iter().zip(options).enumerate() {
        let circle = Rect::new(rect.x, rect.y, 12, 12);
        canvas.round(circle, 4, ring);
        canvas.round(circle.inset(1), 3, colors.field);
        if index == selected {
            canvas.round(circle.inset(3), 2, colors.field_text);
            if is_focused(view, placed) {
                canvas.dotted(Rect::new(rect.x + 14, rect.y, rect.w - 13, 12), color);
            }
        }
        canvas.text(rect.x + 17, rect.y + 2, label, theme.control_font.into(), color);
    }
}

pub fn select(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, chosen: &str) {
    let colors = &theme.colors;
    let rect = placed.rect;
    let Rect { x, y, w, h } = rect;
    let arrow = Rect::new(x + w - h + 2, y + 2, h - 4, h - 4);
    let mut arrow_color = colors.button_text;
    if theme.bevel == Bevel::Flat {
        let line = if is_hovered(view, placed) { colors.select } else { colors.frame };
        outlined(canvas, theme, rect, colors.field, line, i32::from(theme.radius));
        arrow_color = colors.field_text;
    } else {
        field(canvas, theme, rect);
        raised(canvas, theme, arrow, colors.button, false, 0);
    }
    let face = theme.control_font.into();
    canvas.text(x + 6, y + centered(h, LETTER), chosen, face, colors.field_text);
    mark_in(canvas, arrow, Glyph::Down, arrow_color);
    if is_focused(view, placed) {
        canvas.dotted(Rect::new(x + 3, y + 3, w - h - 2, h - 6), colors.field_text);
    }
}

pub fn menu(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, label: &str) {
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    let mut color = colors.menu_text;
    if placed.id().is_some_and(|id| view.is_open(placed.window, id)) {
        canvas.rect(Rect::new(x, y, w, h - 1), colors.select);
        color = colors.select_text;
    }
    canvas.text(x + 6, y + centered(h, LETTER), label, theme.control_font.into(), color);
}

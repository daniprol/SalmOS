//! Buttons, checkboxes and radio options.

use os_core::theme::{Bevel, Color, Glyph, Primary};
use os_core::{ButtonKind, IconName, Theme, UiNode};

use super::shapes::{field, is_flat, outlined, raised};
use super::smooth::{self, focus_ring, hover_patch, readable, state_color, tint};
use super::{ink, is_focused, is_hovered, is_pressed};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::{Face, LETTER, shorten, text_width};
use crate::ui::icons::TOOL_SIZE;
use crate::ui::layout::{Parts, Placed, Surface, key_face, tab_key_width};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::{faded_label, is_smooth};
use crate::ui::view_state::ViewState;

/// How one button looks, from its node.
struct Look<'a> {
    label: &'a str,
    kind: ButtonKind,
    disabled: bool,
    icon: Option<IconName>,
    active: bool,
}

pub fn button(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Button { id, label, kind, disabled, icon, active, .. } = &*placed.node else {
        return;
    };
    let look = Look { label, kind: *kind, disabled: *disabled, icon: *icon, active: *active };
    if look.kind == ButtonKind::Quiet && !view.is_near(placed.window, id) {
        return;
    }
    match (look.kind, look.icon) {
        (ButtonKind::Ghost, _) => ghost_button(canvas, theme, view, placed, label),
        (ButtonKind::Fix, _) => fix_button(canvas, theme, view, placed, label),
        (_, Some(icon)) if label.is_empty() => {
            tool_button(canvas, theme, view, placed, icon, &look);
        }
        (ButtonKind::Plain | ButtonKind::Quiet, _) => {
            plain_button(canvas, theme, view, placed, &look)
        }
        _ if is_smooth(theme) => smooth_button(canvas, theme, view, placed, &look),
        _ => pixel_button(canvas, theme, view, placed, &look),
    }
}

/// Only a picture, without a frame until the mouse is on it.
fn tool_button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    icon: IconName,
    look: &Look,
) {
    let (colors, rect) = (&theme.colors, placed.rect);
    let pressed = is_pressed(view, placed);
    let shows_ground = look.active || (!look.disabled && (pressed || is_hovered(view, placed)));
    let mut color = ink(theme, placed.surface);
    if shows_ground && is_smooth(theme) {
        let alpha = if pressed || look.active { 0.24 } else { 0.14 };
        let radius = f32::from(theme.radius.min(6));
        canvas.fill_round(rect, radius, Fill { alpha, ..Fill::solid(colors.select) });
    } else if shows_ground {
        raised(canvas, theme, rect, colors.button, pressed || look.active, 0);
        color = colors.button_text;
    }
    if look.disabled {
        let ground = if placed.surface == Surface::MenuBar { colors.menu } else { colors.face };
        color = tint(ground, color, 35);
    }
    let (x, y) = (rect.x + centered(rect.w, TOOL_SIZE), rect.y + centered(rect.h, TOOL_SIZE));
    canvas.tool(x as f32, y as f32, icon, color);
    if is_focused(view, placed) {
        if is_smooth(theme) {
            focus_ring(canvas, theme, rect.inset(2), f32::from(theme.radius.min(6)));
        } else {
            canvas.dotted(rect.inset(2), color);
        }
    }
}

fn plain_button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    look: &Look,
) {
    let (colors, rect) = (&theme.colors, placed.rect);
    let ink = ink(theme, placed.surface);
    let on_face = if is_smooth(theme) { readable(colors.select, colors.face, ink) } else { ink };
    let color = if look.disabled { colors.dim } else { on_face };
    if !look.disabled && is_hovered(view, placed) && is_smooth(theme) {
        hover_patch(canvas, rect, f32::from(theme.radius.min(6)), colors.select);
    }
    button_label(canvas, theme, rect, look.label, color);
    if is_focused(view, placed) || (!is_smooth(theme) && is_hovered(view, placed)) {
        canvas.dotted(rect.inset(1), color);
    }
}

fn pixel_button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    look: &Look,
) {
    let colors = &theme.colors;
    let mut rect = placed.rect;
    let (mut fill, mut color) = (colors.button, colors.button_text);
    if look.kind == ButtonKind::Primary {
        match theme.primary {
            Primary::Outline => canvas.rect(rect.inset(-1), colors.frame),
            Primary::Fill => (fill, color) = (colors.select, colors.select_text),
            Primary::Ring => {
                canvas.round(rect, 4, colors.frame);
                canvas.round(rect.inset(2), 3, colors.face);
                rect = rect.inset(3);
            }
        }
    }
    if look.disabled {
        (fill, color) = (colors.button, faded_label(colors));
    }
    let pressed = !look.disabled && (look.active || is_pressed(view, placed));
    if pressed && is_flat(theme) {
        (fill, color) = (color, fill);
    }
    let radius = i32::from(theme.radius);
    if theme.bevel == Bevel::Flat && !look.disabled && is_hovered(view, placed) {
        outlined(canvas, theme, rect, fill, colors.select, radius);
    } else {
        raised(canvas, theme, rect, fill, pressed, radius);
    }
    let moved = i32::from(pressed && theme.bevel != Bevel::Flat);
    button_label(
        canvas,
        theme,
        Rect { x: rect.x + moved, y: rect.y + moved, ..rect },
        look.label,
        color,
    );
    if is_focused(view, placed) {
        let Rect { x, y, w, h } = rect;
        canvas.dotted(Rect::new(x + 4, y + 3, w - 8, h - 6), color);
    }
}

fn smooth_button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    look: &Look,
) {
    let is_primary = look.kind == ButtonKind::Primary || look.active;
    let colors = &theme.colors;
    let mut rect = placed.rect;
    let radius = i32::from(theme.radius);
    if look.disabled {
        canvas.ring(rect, radius as f32, canvas.hair(1.0), colors.frame, 1.0);
        return button_label(canvas, theme, rect, look.label, colors.dim);
    }
    let (fill, color) = if is_primary {
        (colors.select, colors.select_text)
    } else if look.kind == ButtonKind::Accent {
        (colors.button, readable(colors.select, colors.button, colors.button_text))
    } else {
        (colors.button, colors.button_text)
    };
    let pressed = is_pressed(view, placed);
    let fill = state_color(fill, is_hovered(view, placed), pressed);
    if pressed && theme.bevel == Bevel::Drop {
        // Down onto its shadow.
        (rect.x, rect.y) = (rect.x + 2, rect.y + 2);
    }
    if is_primary && theme.line < 2 {
        let sheen = if pressed { 0 } else { theme.sheen.saturating_mul(2) };
        canvas.fill_round(rect, radius as f32, Fill { sheen, ..Fill::solid(fill) });
    } else {
        raised(canvas, theme, rect, fill, pressed, radius);
    }
    button_label(canvas, theme, rect, look.label, color);
    if is_focused(view, placed) {
        focus_ring(canvas, theme, rect, radius as f32);
    }
}

fn button_label(canvas: &mut Canvas, theme: &Theme, rect: Rect, label: &str, color: Color) {
    let face = Face::from(theme.control_font);
    let label = shorten(face, label, rect.w - 4);
    let x = rect.x + centered(rect.w + 1, text_width(face, &label));
    canvas.text(x, rect.y + centered(rect.h, LETTER), &label, face, color);
}

/// A suggestion from the agent. The key at its end accepts it.
fn ghost_button(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    label: &str,
) {
    let colors = &theme.colors;
    let Rect { x, y, w, h } = placed.rect;
    let text_y = y + centered(h, LETTER);
    let mut key = Rect::new(x + w - tab_key_width(theme) - 5, 0, tab_key_width(theme), 10);
    if is_smooth(theme) {
        let radius = f32::from(theme.radius);
        let alpha = match (is_hovered(view, placed), is_pressed(view, placed)) {
            (_, true) => 0.28,
            (true, false) => 0.18,
            (false, false) => 0.1,
        };
        canvas.fill_round(placed.rect, radius, Fill { alpha, ..Fill::solid(colors.agent) });
        let line = canvas.hair(f32::from(theme.line).max(1.5));
        canvas.dashed_ring(placed.rect, radius, line, colors.agent);
        if is_focused(view, placed) {
            focus_ring(canvas, theme, placed.rect, radius);
        }
        key.h = 12;
    } else {
        canvas.dotted(placed.rect, colors.agent);
    }
    let face = theme.control_font.into();
    let label = shorten(face, label, key.x - x - 9);
    canvas.text(x + 7, text_y, &label, face, ink(theme, placed.surface));
    key.y = y + centered(h, key.h);
    key_cap(canvas, theme, key, "Tab", 2, text_y);
}

/// The filled label that shows a key, such as `Tab`.
pub fn key_cap(canvas: &mut Canvas, theme: &Theme, rect: Rect, key: &str, pad: i32, text_y: i32) {
    let colors = &theme.colors;
    let radius = if is_smooth(theme) { 3 } else { 0 };
    canvas.round(rect, radius, colors.agent);
    canvas.text(rect.x + pad, text_y, key, key_face(theme), colors.agent_text);
}

fn fix_button(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, label: &str) {
    let colors = &theme.colors;
    let rect = placed.rect;
    if is_smooth(theme) {
        let (hovered, pressed) = (is_hovered(view, placed), is_pressed(view, placed));
        canvas.round(rect, 3, state_color(colors.warn, hovered, pressed));
        if theme.line > 1 {
            canvas.ring(rect, 3.0, canvas.hair(f32::from(theme.line)), colors.frame, 1.0);
        }
        if is_focused(view, placed) {
            focus_ring(canvas, theme, rect, 3.0);
        }
    } else {
        canvas.rect(rect, colors.warn_text);
        canvas.rect(rect.inset(1), colors.warn);
    }
    canvas.text(rect.x + 6, rect.y + 3, label, theme.control_font.into(), colors.warn_text);
}

/// True for a box without a frame on a background of its own color: it needs a line around it.
fn blends_in(theme: &Theme, placed: &Placed) -> bool {
    theme.bevel == Bevel::Drop && placed.surface == Surface::Field
}

pub fn checkbox(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Checkbox { label, checked, done_style, .. } = &*placed.node else { return };
    let Rect { x, y, w, h } = placed.rect;
    let smooth = is_smooth(theme);
    let is_done = *checked && *done_style;
    let mut color = ink(theme, placed.surface);
    // Dim text is only readable on the window's face.
    if is_done && placed.surface == Surface::Face {
        color = theme.colors.dim;
    }
    let face = if smooth { theme.body_font } else { theme.control_font }.into();
    let label = shorten(face, label, w - 17);
    canvas.text(x + 17, y + 2, &label, face, color);
    if is_done {
        canvas.rule(Rect::new(x + 16, y + 6, text_width(face, &label), 1), color);
    }
    if smooth {
        return smooth::check_mark(canvas, theme, view, placed, *checked);
    }
    let square = Rect::new(x, y, 12, 12);
    field(canvas, theme, square);
    if blends_in(theme, placed) {
        canvas.rect(square, color);
        canvas.rect(square.inset(1), theme.colors.field);
    }
    if *checked {
        let lift = i32::from(theme.check == Glyph::Tick);
        let (mark_x, mark_y) = ((x + 3) as f32, (y + 3 - lift) as f32);
        canvas.mark(mark_x, mark_y, theme.check, theme.colors.field_text);
    }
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
    let color = ink(theme, placed.surface);
    if is_smooth(theme) {
        return smooth::radio(canvas, theme, view, placed, options, selected, color);
    }
    let Parts::Options(boxes) = &placed.parts else { return };
    let colors = &theme.colors;
    let ring = match theme.bevel {
        _ if blends_in(theme, placed) => color,
        Bevel::Thick => colors.shadow,
        Bevel::Drop => colors.field,
        Bevel::Flat | Bevel::Boxed => colors.frame,
    };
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

//! The agent box: its ground, and the chips that say what a request is about.

use os_core::theme::{Bevel, SoftShadow};
use os_core::{ButtonKind, IconName, Theme, UiNode};

use super::buttons::key_cap;
use super::is_hovered;
use super::shapes::{field, field_outline, raised, scroll_bar};
use super::smooth::input_glow;
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::{LETTER, shorten};
use crate::ui::icons::{ICON_SIZE, TOOL_SIZE};
use crate::ui::layout::{Parts, Placed};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

/// The least opacity of the shadow, because the box is above everything.
const SHADOW: u8 = 26;

pub fn ground(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let Parts::AgentBox(part) = &placed.parts else { return };
    let (colors, rect) = (&theme.colors, placed.rect);
    if is_smooth(theme) {
        let radius = i32::from(theme.window_radius.min(14));
        let opacity = theme.soft_shadow.opacity.max(SHADOW);
        let shadow = SoftShadow { opacity, ..theme.soft_shadow };
        canvas.soft_shadow(rect, radius, colors.dark, shadow);
        if theme.bevel == Bevel::Drop {
            canvas.round(Rect { x: rect.x + 4, y: rect.y + 4, ..rect }, radius, colors.dark);
        }
        canvas.fill_round(rect, radius as f32, Fill::solid(colors.face));
        let width = canvas.hair(f32::from(theme.line).max(1.6));
        canvas.ring(rect, radius as f32, width, colors.agent, 1.0);
    } else {
        if matches!(theme.bevel, Bevel::Flat | Bevel::Drop) {
            canvas.rect(Rect { x: rect.x + 3, y: rect.y + 3, ..rect }, colors.dark);
            canvas.rect(rect, colors.frame);
            canvas.rect(rect.inset(1), colors.face);
        } else {
            raised(canvas, theme, rect, colors.face, false, 0);
        }
        canvas.edge(rect.inset(2), colors.agent, colors.agent);
    }
    for (x, y, failed) in &part.sparks {
        let color = if *failed { colors.warn } else { colors.agent };
        canvas.spark(*x as f32, *y as f32, color);
    }
    if let Some(line) = part.line {
        canvas.rule(line, colors.frame);
    }
    if let Some(scroll) = &part.scroll {
        scroll_bar(canvas, theme, scroll);
    }
    let Some((input, key)) = part.input else { return };
    let has_keyboard = view.is_asking();
    if has_keyboard && is_smooth(theme) {
        input_glow(canvas, theme, input);
    }
    field(canvas, theme, input);
    if has_keyboard && is_smooth(theme) {
        field_outline(canvas, theme, input, colors.agent);
    }
    canvas.spark((input.x + 7) as f32, (key.y + 3) as f32, colors.agent);
    let text_y = key.y + centered(key.h, LETTER);
    key_cap(canvas, theme, key, "Enter", if is_smooth(theme) { 3 } else { 2 }, text_y);
}

/// The window or the widget that a request is about. A click on it drops it.
pub fn chip(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Button { label, icon, kind, .. } = &*placed.node else { return };
    let (colors, rect) = (&theme.colors, placed.rect);
    let is_everything = *kind == ButtonKind::Plain;
    let tone = if is_everything { colors.dim } else { colors.agent };
    if is_smooth(theme) {
        let radius = f32::from(theme.radius.min(7));
        let alpha = if is_hovered(view, placed) { 0.2 } else { 0.12 };
        canvas.fill_round(rect, radius, Fill { alpha, ..Fill::solid(tone) });
        if theme.line > 1 {
            canvas.ring(rect, radius, canvas.hair(1.0), colors.frame, 1.0);
        }
    } else {
        canvas.edge(rect, colors.dim, colors.dim);
    }
    let mut text_x = rect.x + 7;
    if let Some(icon) = icon {
        canvas.icon(rect.x + 3, rect.y + centered(rect.h, ICON_SIZE), *icon, theme);
        text_x = rect.x + 23;
    }
    let close_w = if is_everything { 0 } else { TOOL_SIZE + 5 };
    let face = theme.body_font.into();
    let text = shorten(face, label, rect.right() - close_w - 4 - text_x);
    canvas.text(text_x, rect.y + centered(rect.h, LETTER), &text, face, colors.text);
    if !is_everything {
        let y = rect.y + centered(rect.h, TOOL_SIZE);
        let x = rect.right() - TOOL_SIZE - 5;
        canvas.tool(x as f32, y as f32, IconName::Close, colors.dim);
    }
}

/// What is behind the suggestion at the corner of a window, so that it can be read above anything.
pub fn suggestion_ground(canvas: &mut Canvas, theme: &Theme, rect: Rect) {
    let colors = &theme.colors;
    if is_smooth(theme) {
        let shadow = SoftShadow { blur: 10, y: 3, opacity: 22 };
        canvas.soft_shadow(rect, i32::from(theme.radius), colors.dark, shadow);
        canvas.fill_round(rect, f32::from(theme.radius), Fill::solid(colors.face));
    } else {
        canvas.rect(rect, colors.face);
    }
}

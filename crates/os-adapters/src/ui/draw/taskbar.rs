//! The bar at the edge of the screen, with the Ask button that only the OS can draw.

use os_core::theme::{BarPlace, Bevel, Color};
use os_core::{ButtonKind, IconName, Theme, UiNode};

use super::shapes::raised;
use super::smooth::{hover_patch, state_color};
use super::{is_hovered, is_pressed};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::{LETTER, shorten, text_width};
use crate::ui::icons::{ICON_SIZE, MARK_SIZE};
use crate::ui::layout::{ASK_KEY, Placed, ask_key_width, key_face};
use crate::ui::rect::{FineRect, Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

/// Without at least this many letters of a title, there is only the icon.
const LEAST_TITLE: i32 = 24;

/// Themes whose buttons stand out from a surface, such as Windows 95.
fn has_bevels(theme: &Theme) -> bool {
    !is_smooth(theme) && matches!(theme.bevel, Bevel::Thick | Bevel::Boxed)
}

pub fn ground(canvas: &mut Canvas, theme: &Theme, placed: &Placed) {
    let (colors, rect) = (&theme.colors, placed.rect);
    let at_top = theme.bar == BarPlace::Top;
    let line = Rect { y: if at_top { rect.bottom() - 1 } else { rect.y }, h: 1, ..rect };
    if is_smooth(theme) {
        let fill = Fill { glass: theme.glass, ..Fill::solid(colors.menu) };
        canvas.fill_round(rect, 0.0, fill);
        return canvas.rule(line, colors.frame);
    }
    canvas.rect(rect, colors.menu);
    let color = match (has_bevels(theme), at_top) {
        (true, true) => colors.shadow,
        (true, false) => colors.hilite,
        _ => colors.frame,
    };
    canvas.rect(line, color);
}

/// The ground of the menu or of a window's button. `on` means open or in front.
fn part_ground(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    on: bool,
) -> Color {
    let (colors, rect) = (&theme.colors, placed.rect);
    let pressed = on || is_pressed(view, placed);
    if has_bevels(theme) {
        raised(canvas, theme, rect, colors.button, pressed, 0);
        return colors.button_text;
    }
    if is_smooth(theme) {
        let radius = f32::from(theme.radius.min(6));
        if pressed {
            canvas.fill_round(rect, radius, Fill { alpha: 0.16, ..Fill::solid(colors.select) });
        } else if is_hovered(view, placed) {
            hover_patch(canvas, rect, radius, colors.menu_text);
        }
        return colors.menu_text;
    }
    if pressed {
        canvas.rect(rect, colors.select);
        return colors.select_text;
    }
    colors.menu_text
}

/// The first menu of the taskbar. Others can only come from a patch.
pub fn is_start_menu(placed: &Placed) -> bool {
    placed.window.is_empty() && placed.rect.x < ICON_SIZE
}

pub fn start_menu(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    label: &str,
) {
    let on = placed.id().is_some_and(|id| view.is_open(placed.window, id));
    let color = part_ground(canvas, theme, view, placed, on);
    let Rect { x, y, w, h } = placed.rect;
    canvas.icon(x + 4, y + centered(h, ICON_SIZE), IconName::Agent, theme);
    if w > text_width(theme.control_font.into(), label) + ICON_SIZE {
        let text_y = y + centered(h, LETTER);
        canvas.text(x + 24, text_y, label, theme.control_font.into(), color);
    }
}

pub fn window_button(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Button { label, icon, active, kind, .. } = &*placed.node else { return };
    let (colors, Rect { x, y, w, h }) = (&theme.colors, placed.rect);
    let mut color = part_ground(canvas, theme, view, placed, *active);
    if *kind == ButtonKind::Plain {
        color = colors.dim;
    }
    if *active && is_smooth(theme) {
        // A short line at the edge of the screen.
        let edge = if theme.bar == BarPlace::Top { y as f32 - 3.0 } else { (y + h) as f32 + 1.6 };
        let mark = FineRect { x: (x + w / 2 - 5) as f32, y: edge, w: 10.0, h: 2.0 };
        canvas.fill_round(mark, 1.0, Fill::solid(colors.select));
    }
    let has_title = w >= ICON_SIZE + 8 + LEAST_TITLE;
    let icon_x = if has_title { x + 4 } else { x + centered(w, ICON_SIZE) };
    let icon = icon.unwrap_or(IconName::File);
    canvas.icon(icon_x, y + centered(h, ICON_SIZE), icon, theme);
    if has_title {
        let face = theme.body_font.into();
        let title = shorten(face, label, w - 28);
        canvas.text(x + 24, y + centered(h, LETTER), &title, face, color);
    }
}

pub fn ask_button(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let UiNode::Button { label, active, .. } = &*placed.node else { return };
    let (colors, rect) = (&theme.colors, placed.rect);
    let pressed = is_pressed(view, placed);
    if is_smooth(theme) {
        let radius = f32::from(theme.radius);
        let fill = state_color(colors.agent, is_hovered(view, placed), pressed);
        let sheen = theme.sheen.saturating_mul(2);
        canvas.fill_round(rect, radius, Fill { sheen, ..Fill::solid(fill) });
        if theme.line > 1 {
            canvas.ring(rect, radius, canvas.hair(f32::from(theme.line)), colors.frame, 1.0);
        }
        if *active {
            canvas.ring(rect.inset(-2), radius + 2.0, 1.2, colors.agent, 0.7);
        }
    } else if has_bevels(theme) {
        raised(canvas, theme, rect, colors.agent, *active || pressed, 0);
    } else {
        canvas.rect(rect, colors.agent);
    }
    let (ink, text_y) = (colors.agent_text, rect.y + centered(rect.h, LETTER));
    let spark_y = rect.y + centered(rect.h, MARK_SIZE);
    canvas.spark((rect.x + 7) as f32, spark_y as f32, ink);
    let face = theme.control_font.into();
    canvas.text(rect.x + 18, text_y, label, face, ink);

    let (text_w, key_w) = (text_width(face, label), ask_key_width(theme));
    if rect.w < text_w + 24 + key_w {
        return;
    }
    let key = Rect::new(rect.right() - key_w - 5, rect.y + centered(rect.h, 12), key_w, 12);
    if is_smooth(theme) {
        canvas.fill_round(key, 3.0, Fill { alpha: 0.22, ..Fill::solid(ink) });
    }
    canvas.text(key.x + 3, text_y, ASK_KEY, key_face(theme), ink);
}

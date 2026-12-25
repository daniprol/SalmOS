//! Window frames and title bars.

use os_core::Theme;
use os_core::theme::{Color, Frame, SoftShadow, TitleButtons, TitleFill, WindowAction};

use super::shapes::{mark_in, raised, scroll_bar};
use super::smooth::{hover_patch, tint};
use crate::ui::canvas::Canvas;
use crate::ui::canvas::color::Fill;
use crate::ui::font::LETTER;
use crate::ui::icons::MARK_SIZE;
use crate::ui::layout::{Parts, Placed, ScreenLayout, WindowPart};
use crate::ui::rect::{FineRect, Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

/// Everything of a window except its content. The `active` one has the keyboard.
pub fn window(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed, active: bool) {
    let Parts::Window(part) = &placed.parts else { return };
    let title_ground = if active { theme.colors.title } else { theme.colors.title_off };
    let hovered = match &view.hovered_title {
        Some((window, action)) if window == placed.window => Some(*action),
        _ => None,
    };
    if let Some(tab) = part.tab {
        // The lower edge is hidden behind the body.
        let Rect { x, y, w, h } = tab;
        canvas.rect(tab, theme.colors.dark);
        canvas.rect(Rect::new(x + 1, y + 1, w - 2, h - 1), theme.colors.hilite);
        canvas.rect(Rect::new(x + 2, y + 2, w - 3, h - 2), title_ground);
        title_bar(canvas, theme, part, active, hovered);
        raised(canvas, theme, part.body, theme.colors.face, false, 0);
    } else {
        if is_smooth(theme) {
            smooth_frame(canvas, theme, part, title_ground, active);
        } else {
            frame(canvas, theme, part);
        }
        title_bar(canvas, theme, part, active, hovered);
    }
    if let Some(area) = &part.scroll {
        scroll_bar(canvas, theme, area);
    }
}

/// The outline of the window that a request is about, and the spark of the one that the agent works
/// on.
pub fn agent_marks(canvas: &mut Canvas, theme: &Theme, layout: &ScreenLayout, frame: &Placed) {
    let Parts::Window(part) = &frame.parts else { return };
    let agent = theme.colors.agent;
    canvas.set_clip(frame.clip);
    if layout.asked_about == Some(frame.window) {
        if is_smooth(theme) {
            let radius = f32::from(theme.window_radius);
            canvas.ring(part.body, radius, 2.0, agent, 1.0);
        } else {
            canvas.edge(part.body, agent, agent);
            canvas.edge(part.body.inset(1), agent, agent);
        }
    }
    if layout.worked_on == Some(frame.window) {
        let x = part.title_x + part.title_w + 6;
        let y = part.title_bar.y + centered(part.title_bar.h, MARK_SIZE);
        if x + MARK_SIZE < part.between_buttons.1 {
            canvas.spark(x as f32, y as f32, agent);
        }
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

/// The same shape again, moved down and to the right. Only the two sides that show are drawn.
fn hard_shadow(canvas: &mut Canvas, rect: Rect, radius: i32, offset: i32, color: Color) {
    let below = Rect { x: rect.x + offset, y: rect.y + offset, ..rect };
    let clip = canvas.clip();
    let right = Rect { x: rect.right() - radius, w: radius + offset, ..below };
    let bottom = Rect { y: rect.bottom() - radius, h: radius + offset, ..below };
    for side in [right, bottom] {
        canvas.set_clip(side.intersect(clip));
        canvas.round(below, radius, color);
    }
    canvas.set_clip(clip);
}

/// A frame with round corners on a blurred or a hard shadow. The window may be of glass.
fn smooth_frame(
    canvas: &mut Canvas,
    theme: &Theme,
    part: &WindowPart,
    title_ground: Color,
    active: bool,
) {
    let colors = &theme.colors;
    let (rect, radius) = (part.body, i32::from(theme.window_radius));
    let opacity = theme.soft_shadow.opacity / if active { 1 } else { 2 };
    canvas.soft_shadow(rect, radius, colors.dark, SoftShadow { opacity, ..theme.soft_shadow });
    if theme.shadow > 0 {
        hard_shadow(canvas, rect, radius, i32::from(theme.shadow), colors.dark);
    }
    let glass = theme.glass;
    let radius = radius as f32;
    canvas.fill_round(rect, radius, Fill { glass, ..Fill::solid(colors.face) });
    let line = canvas.hair(f32::from(theme.border));
    let title_end = part.title_bar.bottom() as f32;
    if title_ground != colors.face {
        let inside = FineRect::from(rect).inset(line);
        let ground = FineRect { h: title_end - inside.y, ..inside };
        canvas.fill_top(ground, radius - line, Fill { glass, ..Fill::solid(title_ground) });
    }
    if theme.line > 1 {
        let below_title = FineRect { y: title_end, h: line, ..rect.into() };
        canvas.rect(below_title, colors.frame);
    }
    canvas.ring(rect, radius, line, colors.frame, 1.0);
}

fn title_bar(
    canvas: &mut Canvas,
    theme: &Theme,
    part: &WindowPart,
    active: bool,
    hovered: Option<WindowAction>,
) {
    let colors = &theme.colors;
    let (ground, ink) = if active {
        (colors.title, colors.title_text)
    } else {
        (colors.title_off, colors.title_off_text)
    };
    let bar = part.title_bar;
    if !is_smooth(theme) {
        canvas.round_top(bar, (i32::from(theme.window_radius) - 1).max(0), ground);
    }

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
        let is_hovered = hovered == Some(button.action);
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
            TitleButtons::Plain => {
                if is_hovered && is_smooth(theme) {
                    hover_patch(canvas, button.face, f32::from(theme.radius.min(6)), ink);
                }
            }
            TitleButtons::Dots => {
                let color = match button.action {
                    _ if !active && !is_hovered => colors.frame,
                    WindowAction::Close => Color(0xff_5f57),
                    WindowAction::Minimize => Color(0xfe_bc2e),
                    WindowAction::Zoom => Color(0x28_c840),
                };
                let color = if is_hovered { tint(color, Color(0), 15) } else { color };
                canvas.round(button.face, button.face.w / 2, color);
                continue;
            }
        }
        mark_in(canvas, button.face, button.glyph, mark_color);
    }
}

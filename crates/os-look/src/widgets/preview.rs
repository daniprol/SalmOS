//! A small desktop in a theme, for choosing one. It is drawn by the same painters as the real one,
//! so a theme can't look better here than it is.

use std::sync::Arc;

use vello_cpu::Pixmap;

use super::*;

/// `w` by `h` logical pixels. Everything on it is smaller than in the real one. The words are the
/// title of the window and the label of its checkbox.
pub fn preview(
    t: &Theme,
    [title, label]: [&str; 2],
    (w, h): (f32, f32),
    scale: f32,
) -> Arc<Pixmap> {
    let smaller = match t.family {
        Family::Win95 => 1.,
        Family::Xp | Family::Mac | Family::Breeze | Family::Xfce => 1.75,
        _ => 2.1,
    };
    let is_small = t.family == Family::Win95;
    let mut c = Canvas::new(w * smaller, h * smaller, scale / smaller);
    c.begin();
    let (w, h) = (c.w, c.h);
    let mut ui = Ui { canvas: &mut c, theme: t, front: true };
    ui.wallpaper();
    let frame =
        if is_small { rect(12., 7., w - 24., h - 14.) } else { rect(26., 16., w - 64., h - 28.) };
    let parts = window_boxes(t, frame, false);
    let title =
        Title { text: title, icon: "notes", color: 0, hovered: None, mark: None, news: None };
    ui.window(frame, &parts, title);
    ui.page(parts.content);
    let inside = parts.content.inset(if is_small { 4. } else { 11. });
    if !is_small {
        ui.canvas.label(rect(inside.x, inside.y, inside.w, 24.), "Aa", t.heading, t.text, 0.);
    }
    let y = inside.bottom() - t.control_h;
    let button_w = t.button_w("OK", false).min(if is_small { 46. } else { 80. });
    let button = rect(inside.right() - button_w, y, button_w, t.control_h);
    ui.button(button, "OK", None, Kind::Primary, State::Normal);
    ui.checkbox(rect(inside.x, y, 100., t.control_h), label, true, false);
    c.finish();
    Arc::new(c.pix)
}

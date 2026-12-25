//! The parts of a `Preview`: a picture of a desktop, and the name of its theme below.

use os_core::TextStyle;
use os_look::Theme;

use super::size::{Size, line_height};
use crate::ui::rect::Rect;

/// The widest a picture gets. It is always half as high as it is wide.
const WIDEST: i32 = 220;
const ABOVE_LABEL: i32 = 4;

pub fn preview_size(label: &str, width: i32, theme: &Theme) -> Size {
    let w = width.min(WIDEST);
    let line_h = line_height(theme, TextStyle::Normal);
    Size { w, h: w / 4 * 2 + if label.is_empty() { 0 } else { ABOVE_LABEL + line_h } }
}

/// The picture in the box of a `Preview`, and the place of the name.
pub fn preview_parts(preview: Rect) -> (Rect, Rect) {
    // The names of a grid are in line, even if the cells differ by a pixel.
    let picture = Rect { h: preview.h.min(preview.w / 4 * 2), ..preview };
    let top = picture.bottom() + ABOVE_LABEL;
    (picture, Rect::new(preview.x, top, preview.w, preview.bottom() - top))
}

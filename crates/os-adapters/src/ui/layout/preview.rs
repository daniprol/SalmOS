//! The parts of a `Preview`: a picture of a desktop, and the name of its theme below.

use os_core::Theme;

use super::size::Size;
use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;

pub const PICTURE_W: i32 = 116;
pub const PICTURE_H: i32 = 64;

pub fn preview_size(label: &str, theme: &Theme) -> Size {
    let label_h = match (label.is_empty(), is_smooth(theme)) {
        (true, _) => 0,
        (false, true) => 17,
        (false, false) => 14,
    };
    Size { w: PICTURE_W, h: PICTURE_H + label_h }
}

/// The picture in the box of a `Preview`. The rest is for the name.
pub fn picture_rect(preview: Rect) -> Rect {
    Rect { h: preview.h.min(PICTURE_H), ..preview }
}

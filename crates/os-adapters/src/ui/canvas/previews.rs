//! Small pictures of desktops in other themes, for the widget `Preview`. Each one is drawn when it
//! shows for the first time, so that a page full of them costs no more than a page of photos.

use std::collections::HashMap;
use std::rc::Rc;

use os_core::Theme;

use super::Canvas;
use super::color::{mix, parts_of_256};
use crate::ui::rect::Rect;

/// The themes that a `Preview` can show. Pictures are at screen resolution, so this belongs to
/// canvases of one scale.
#[derive(Default)]
pub struct Previews {
    themes: Vec<Theme>,
    /// By the id of the theme, with the width in logical pixels.
    drawn: HashMap<String, (i32, Rc<Vec<u32>>)>,
}

impl Previews {
    pub fn new(themes: &[Theme]) -> Self {
        Previews { themes: themes.to_vec(), drawn: HashMap::new() }
    }

    /// The picture of a theme, `w` logical pixels wide. `None` when this screen doesn't know the
    /// theme, because it is a file on somebody else's computer.
    pub fn picture(
        &mut self,
        id: &str,
        w: i32,
        draw: impl FnOnce(&Theme) -> Vec<u32>,
    ) -> Option<Rc<Vec<u32>>> {
        if let Some((_, pixels)) = self.drawn.get(id).filter(|(known_w, _)| *known_w == w) {
            return Some(pixels.clone());
        }
        let pixels = Rc::new(draw(self.themes.iter().find(|theme| theme.id == id)?));
        self.drawn.insert(id.into(), (w, pixels.clone()));
        Some(pixels)
    }
}

impl Canvas {
    /// Copies a picture that has the size of `rect` at screen resolution, with round corners.
    pub fn copy_round(&mut self, rect: Rect, radius: f32, picture: &[u32]) {
        let (area, scale) = (self.on_screen(rect), self.scale);
        let (left, top, w, h) = (rect.x * scale, rect.y * scale, rect.w * scale, rect.h * scale);
        let radius = radius * scale as f32;
        // How far a pixel is past the point where a corner begins.
        let past = |at: i32, length: i32| (radius - at.min(length - 1 - at) as f32 - 0.5).max(0.0);
        for (y, row) in self.rows(area) {
            let down = y - top;
            let from = down as usize * w as usize;
            let Some(line) = picture.get(from..from + w as usize) else { return };
            let dy = past(down, h);
            for (x, pixel) in (area.x - left..).zip(row) {
                let color = line[x as usize];
                let dx = past(x, w);
                let covered = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                let is_corner = dx > 0.0 && dy > 0.0;
                *pixel = if is_corner { mix(*pixel, color, parts_of_256(covered)) } else { color };
            }
        }
    }
}

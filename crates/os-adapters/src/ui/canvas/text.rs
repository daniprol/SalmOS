//! Letters, marks and icons.

use os_core::theme::{Color, Colors, Glyph};
use os_core::{IconName, Theme};

use super::Canvas;
use super::color::{Fill, mix};
use crate::ui::font::{BASELINE, Face, advance, outline, pixel};
use crate::ui::icons::{self, Picture};
use crate::ui::rect::{FineRect, Rect};

/// The thickness of the lines of marks and icons.
const MARK_LINE: f32 = 1.0;
const ICON_LINE: f32 = 1.1;

impl Canvas {
    /// `y` is the top of the capital letters.
    pub fn text(&mut self, x: i32, y: i32, text: &str, face: Face, color: Color) {
        self.scaled_text(x, y, text, face, color, 1);
    }

    /// Text that is `size` times as large.
    pub fn scaled_text(&mut self, x: i32, y: i32, text: &str, face: Face, color: Color, size: i32) {
        let mut pen = x as f32;
        for ch in text.chars() {
            if pen >= self.clip().right() as f32 {
                return;
            }
            let next = pen + advance(face, ch) * size as f32;
            if next + (size * 8) as f32 >= self.clip().x as f32 {
                if face.is_outline() {
                    self.outline_letter(pen, y, ch, face, color, size);
                } else {
                    self.pixel_letter(pen as i32, y, ch, face, color, size);
                }
            }
            pen = next;
        }
    }

    fn pixel_letter(&mut self, x: i32, y: i32, ch: char, face: Face, color: Color, size: i32) {
        let pixel_w = if face == Face::Strong { size + 1 } else { size };
        let glyph = pixel::glyph(face, ch);
        for (row, bits) in glyph.rows.iter().enumerate() {
            for column in (0..8).filter(|column| bits & (0x80 >> column) != 0) {
                let left = x + (column - glyph.left) * size;
                self.rect(Rect::new(left, y + row as i32 * size, pixel_w, size), color);
            }
        }
    }

    fn outline_letter(&mut self, x: f32, y: i32, ch: char, face: Face, color: Color, size: i32) {
        if ch.is_whitespace() || advance(face, ch) == 0.0 {
            return;
        }
        let zoom = size as f32;
        if ch == '█' {
            let (y, w, h) = (y as f32 - zoom, advance(face, ch) * zoom, 10.0 * zoom);
            return self.rect(FineRect { x, y, w, h }, color);
        }
        if let Some(lines) = icons::symbol_lines(ch) {
            let corner = (x + zoom / 2.0, y as f32 + zoom / 2.0);
            return self.strokes(corner, lines, zoom, MARK_LINE, color);
        }
        if !outline::has_letter(face, ch) {
            let (y, w) = (y as f32, (advance(face, ch) - 1.0) * zoom);
            let hollow = FineRect { x: x + zoom / 2.0, y, w, h: 7.0 * zoom };
            return self.ring(hollow, 1.0, 0.7 * zoom, color, 1.0);
        }
        let pen_x = x * self.scale as f32;
        let baseline = (y + BASELINE * size) * self.scale;
        let letter_size = outline::size() * (size * self.scale) as f32;
        outline::with_mask(face, ch, letter_size, pen_x, |mask| {
            let left = pen_x.floor() as i32 + mask.left;
            let height = mask.coverage.len() / mask.width.max(1);
            let place = Rect::new(left, baseline + mask.top, mask.width as i32, height as i32);
            let area = place.intersect(self.on_screen(self.clip()));
            let skipped = (area.x - place.x).max(0) as usize;
            for (y, row) in self.rows(area) {
                let mask_row = (y - place.y) as usize * mask.width + skipped;
                for (pixel, covered) in row.iter_mut().zip(&mask.coverage[mask_row..]) {
                    let covered = u32::from(*covered);
                    if covered > 0 {
                        // 255 has to become 256, for all of the color.
                        *pixel = mix(*pixel, color.0, covered + (covered >> 7));
                    }
                }
            }
        });
    }

    /// One of the small marks on buttons and checkboxes.
    pub fn mark(&mut self, x: f32, y: f32, glyph: Glyph, color: Color) {
        self.picture(x, y, icons::mark(glyph), color);
    }

    /// The little star that marks the agent.
    pub fn spark(&mut self, x: f32, y: f32, color: Color) {
        self.picture(x, y, icons::spark(), color);
    }

    fn picture(&mut self, x: f32, y: f32, picture: &Picture, color: Color) {
        if self.smooth {
            self.strokes((x, y), &picture.lines, 1.0, MARK_LINE, color);
        } else {
            self.pixels(x as i32, y as i32, &picture.pixels, |ch| (ch == '#').then_some(color));
        }
    }

    /// The picture on a toolbar button, 9 pixels wide and high.
    pub fn tool(&mut self, x: f32, y: f32, name: IconName, color: Color) {
        let picture = icons::tool(name);
        if self.smooth {
            self.strokes((x, y), &picture.lines, 1.0, ICON_LINE, color);
        } else {
            self.pixels(x as i32, y as i32, &picture.pixels, |ch| (ch == '#').then_some(color));
        }
    }

    /// An icon, 16 pixels wide and high. In Smooth themes it is a line drawing on a tile that
    /// is one pixel larger on each side.
    pub fn icon(&mut self, x: i32, y: i32, name: IconName, theme: &Theme) {
        let colors = &theme.colors;
        let Some(picture) = icons::icon(name) else {
            return self.tool((x + 3) as f32, (y + 3) as f32, name, colors.icon_ink);
        };
        if !self.smooth {
            return self.pixels(x, y, &picture.pixels, |ch| match ch {
                '#' => Some(colors.icon_ink),
                'o' => Some(colors.icon_paper),
                '+' => Some(colors.icon_fill),
                _ => None,
            });
        }
        let (tile_color, ink) = tile_colors(name, colors);
        let tile = Rect::new(x, y, icons::ICON_SIZE, icons::ICON_SIZE).inset(-1);
        self.fill_round(tile, 5.0, Fill { sheen: 18, ..Fill::solid(tile_color) });
        if theme.line > 1 {
            self.ring(tile, 5.0, self.hair(2.0), colors.frame, 1.0);
        }
        self.strokes((x as f32, y as f32), &picture.lines, 1.0, ICON_LINE, ink);
    }

    /// Draws rows of characters. Those without a color are see-through.
    fn pixels(
        &mut self,
        x: i32,
        y: i32,
        rows: &[String],
        color_of: impl Fn(char) -> Option<Color>,
    ) {
        for (row, y) in rows.iter().zip(y..) {
            for (ch, x) in row.chars().zip(x..) {
                if let Some(color) = color_of(ch) {
                    self.set(x, y, color);
                }
            }
        }
    }
}

fn tile_colors(name: IconName, colors: &Colors) -> (Color, Color) {
    match name {
        IconName::Agent => (colors.agent, colors.agent_text),
        IconName::Warning => (colors.warn, colors.warn_text),
        _ => (colors.icon_fill, colors.icon_ink),
    }
}

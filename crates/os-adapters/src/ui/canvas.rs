//! A rectangle of pixels and the few shapes that everything on the screen is made of.

use os_core::OsError;
use os_core::theme::Color;

use super::font::{Face, glyph};
use super::rect::Rect;

/// Larger than any screen. Keeps a wrong size from using up all memory.
const MAX_SIDE: i32 = 16_384;

/// Pixels removed at the end of each row, from the outside in, at a round corner. The index is
/// the radius.
const CORNERS: [&[i32]; 5] = [&[], &[1], &[2, 1], &[3, 1, 1], &[4, 2, 1, 1]];

pub struct Canvas {
    pub width: i32,
    pub height: i32,
    /// `0x00RRGGBB`, row by row.
    pub pixels: Vec<u32>,
    /// Nothing is drawn outside this box.
    clip: Rect,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        let (width, height) = (width.clamp(0, MAX_SIDE), height.clamp(0, MAX_SIDE));
        Canvas {
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
            clip: Rect::new(0, 0, width, height),
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn set_clip(&mut self, clip: Rect) {
        self.clip = clip.intersect(self.bounds());
    }

    pub fn set(&mut self, x: i32, y: i32, color: Color) {
        if self.clip.contains(x, y) {
            self.pixels[y as usize * self.width as usize + x as usize] = color.0;
        }
    }

    /// The visible part of a box, as one slice of pixels per row, with the row's y.
    fn rows(&mut self, rect: Rect) -> impl Iterator<Item = (i32, &mut [u32])> {
        let seen = rect.intersect(self.clip);
        let (left, right) = (seen.x.max(0) as usize, seen.right().max(0) as usize);
        self.pixels
            .chunks_exact_mut(self.width.max(1) as usize)
            .enumerate()
            .skip(seen.y.max(0) as usize)
            .take(if seen.w > 0 { seen.h as usize } else { 0 })
            .map(move |(y, row)| (y as i32, &mut row[left..right]))
    }

    pub fn rect(&mut self, rect: Rect, color: Color) {
        for (_, row) in self.rows(rect) {
            row.fill(color.0);
        }
    }

    /// A box with pixels missing at its corners. Radius 4 is the largest.
    pub fn round(&mut self, rect: Rect, radius: i32, color: Color) {
        self.rounded(rect, radius, color, true);
    }

    /// Rounded at the top only, for title bars.
    pub fn round_top(&mut self, rect: Rect, radius: i32, color: Color) {
        self.rounded(rect, radius, color, false);
    }

    fn rounded(&mut self, rect: Rect, radius: i32, color: Color, bottom_too: bool) {
        let corner = CORNERS[radius.clamp(0, 4) as usize];
        let cut_at = |row: i32| corner.get(row as usize).copied().unwrap_or(0);
        let corner_h = corner.len() as i32;
        let straight = corner_h..(rect.h - corner_h).max(corner_h);
        let middle_h = straight.end - straight.start;
        self.rect(Rect::new(rect.x, rect.y + corner_h, rect.w, middle_h), color);
        for row in (0..rect.h).take(corner_h as usize).chain(straight.end..rect.h) {
            let from_below = if bottom_too { cut_at(rect.h - 1 - row) } else { 0 };
            let cut = cut_at(row).max(from_below);
            self.rect(Rect::new(rect.x + cut, rect.y + row, rect.w - cut * 2, 1), color);
        }
    }

    /// A checkerboard of two colors.
    pub fn dither(&mut self, rect: Rect, even: Color, odd: Color) {
        let left = rect.x.max(self.clip.x);
        for (y, row) in self.rows(rect) {
            let first = (left + y) & 1 != 0;
            for (x, pixel) in row.iter_mut().enumerate() {
                *pixel = if first ^ (x & 1 != 0) { odd.0 } else { even.0 };
            }
        }
    }

    /// Blacks out every second pixel, which makes everything look switched off.
    pub fn dim(&mut self, rect: Rect) {
        let left = rect.x.max(self.clip.x);
        for (y, row) in self.rows(rect) {
            let first_odd = ((left + y + 1) & 1) as usize;
            for pixel in row.iter_mut().skip(first_odd).step_by(2) {
                *pixel = 0;
            }
        }
    }

    /// A dotted outline: two pixels on, one off, all the way around.
    pub fn dotted(&mut self, rect: Rect, color: Color) {
        let (right, bottom) = (rect.right() - 1, rect.bottom() - 1);
        for i in (0..rect.w).filter(|i| i % 3 < 2) {
            self.set(rect.x + i, rect.y, color);
            self.set(right - i, bottom, color);
        }
        for i in (0..rect.h).filter(|i| i % 3 < 2) {
            self.set(right, rect.y + i, color);
            self.set(rect.x, bottom - i, color);
        }
    }

    /// A one pixel outline, lit from the top left.
    pub fn edge(&mut self, rect: Rect, top_left: Color, bottom_right: Color) {
        let Rect { x, y, w, h } = rect;
        self.rect(Rect::new(x, y, w, 1), top_left);
        self.rect(Rect::new(x, y, 1, h), top_left);
        self.rect(Rect::new(x, y + h - 1, w, 1), bottom_right);
        self.rect(Rect::new(x + w - 1, y, 1, h), bottom_right);
    }

    pub fn text(&mut self, x: i32, y: i32, text: &str, face: Face, color: Color) {
        self.scaled_text(x, y, text, face, color, 1);
    }

    /// Text with every pixel drawn `scale` times as large.
    pub fn scaled_text(
        &mut self,
        mut x: i32,
        y: i32,
        text: &str,
        face: Face,
        color: Color,
        scale: i32,
    ) {
        let pixel_w = if face == Face::Strong { scale + 1 } else { scale };
        for ch in text.chars() {
            if x >= self.clip.right() {
                return;
            }
            let glyph = glyph(face, ch);
            for (row, bits) in glyph.rows.iter().enumerate() {
                for column in (0..8).filter(|column| bits & (0x80 >> column) != 0) {
                    let left = x + (column - glyph.left) * scale;
                    let top = y + row as i32 * scale;
                    self.rect(Rect::new(left, top, pixel_w, scale), color);
                }
            }
            x += glyph.advance * scale;
        }
    }

    /// Draws rows of characters, such as an icon. Characters without a color are see-through.
    pub fn picture(
        &mut self,
        x: i32,
        y: i32,
        rows: &[String],
        color_of: impl Fn(char) -> Option<Color>,
    ) {
        for (j, row) in rows.iter().enumerate() {
            for (i, ch) in row.chars().enumerate() {
                if let Some(color) = color_of(ch) {
                    self.set(x + i as i32, y + j as i32, color);
                }
            }
        }
    }

    /// The canvas as a PNG file, with every pixel `scale` times as large.
    pub fn to_png(&self, scale: u32) -> Result<Vec<u8>, OsError> {
        let scale = scale.clamp(1, 8);
        let mut bytes = Vec::with_capacity(self.pixels.len() * 3 * (scale * scale) as usize);
        for row in self.pixels.chunks_exact(self.width.max(1) as usize) {
            for _ in 0..scale {
                for pixel in row {
                    let [_, r, g, b] = pixel.to_be_bytes();
                    for _ in 0..scale {
                        bytes.extend([r, g, b]);
                    }
                }
            }
        }
        let mut file = Vec::new();
        let (width, height) = (self.width as u32 * scale, self.height as u32 * scale);
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&bytes))
            .map_err(|error| OsError::Screen(error.to_string()))?;
        Ok(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: Color = Color(1);

    fn picture_of(canvas: &Canvas) -> Vec<String> {
        canvas
            .pixels
            .chunks(canvas.width as usize)
            .map(|row| row.iter().map(|p| if *p == INK.0 { '#' } else { '.' }).collect())
            .collect()
    }

    #[test]
    fn shapes_stay_inside_the_clip_and_the_canvas() {
        let mut canvas = Canvas::new(4, 3);
        canvas.set_clip(Rect::new(1, 1, 50, 50));
        canvas.rect(Rect::new(-5, -5, 8, 50), INK);
        canvas.text(-3, -2, "outside", Face::Thin, Color(2));
        assert_eq!(picture_of(&canvas)[0], "....");
        canvas.set_clip(Rect::new(9, 9, 5, 5));
        canvas.rect(Rect::new(0, 0, 50, 50), Color(3));
        assert!(!canvas.pixels.contains(&3));
    }

    #[test]
    fn corners_are_cut() {
        let mut canvas = Canvas::new(6, 4);
        canvas.round(Rect::new(0, 0, 6, 4), 2, INK);
        assert_eq!(picture_of(&canvas), ["..##..", ".####.", ".####.", "..##.."]);
    }

    #[test]
    fn dither_and_dim_follow_the_same_checkerboard() {
        let mut canvas = Canvas::new(4, 2);
        canvas.dither(Rect::new(1, 0, 3, 2), Color(9), INK);
        assert_eq!(picture_of(&canvas), [".#.#", "..#."]);
        canvas.rect(Rect::new(0, 0, 4, 2), INK);
        canvas.dim(Rect::new(1, 0, 3, 2));
        assert_eq!(picture_of(&canvas), ["#.#.", "##.#"]);
    }

    #[test]
    fn a_png_is_scaled_and_never_fails_on_an_empty_canvas_silently() {
        let png = Canvas::new(3, 2).to_png(2).unwrap();
        assert_eq!(png[16..24], [0, 0, 0, 6, 0, 0, 0, 4]);
        assert!(Canvas::new(0, 0).to_png(1).is_err());
    }
}

//! A rectangle of pixels and the few shapes that everything on the screen is made of.
//!
//! All positions are logical pixels, and the scale says how many screen pixels one of them
//! covers. Pixel themes draw blocks of that size, Smooth themes use every screen pixel.
//!
//! - [`smooth`], [`lines`]: antialiased boxes, outlines, shadows and lines.
//! - [`color`]: glass, and mixing colors.
//! - [`previews`]: small pictures of other themes, drawn once.
//! - [`text`]: letters, marks and icons.
//! - [`wallpaper`]: the desktop background.

pub mod color;
mod lines;
pub mod previews;
mod smooth;
mod text;
mod wallpaper;

use std::sync::Arc;

use os_core::theme::{Color, Look};
use os_core::{OsError, Theme};

use self::color::{Fill, mix};
use self::previews::Previews;
use self::wallpaper::{Backdrop, backdrop};
use super::rect::{FineRect, Rect};

/// Larger than any screen. Keeps a wrong size from using up all memory.
const MAX_SIDE: i32 = 16_384;
const MAX_SCALE: u32 = 8;

/// Pixels removed at the end of each row, from the outside in, at a stepped corner. The index
/// is the radius.
const CORNERS: [&[i32]; 5] = [&[], &[1], &[2, 1], &[3, 1, 1], &[4, 2, 1, 1]];

pub struct Canvas {
    /// The size in logical pixels.
    pub width: i32,
    pub height: i32,
    /// Screen pixels per logical pixel.
    pub scale: i32,
    /// `0x00RRGGBB`, row by row, at screen resolution.
    pub pixels: Vec<u32>,
    /// Nothing is drawn outside this box, in logical pixels.
    clip: Rect,
    smooth: bool,
    /// What glass shows, even where a window hides it. Empty until [`Canvas::begin`].
    backdrop: Arc<Backdrop>,
    /// What a `Preview` shows. Without it, every preview is an empty box.
    pub previews: Previews,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        Canvas::with_scale(width, height, 1)
    }

    /// `width` and `height` are logical: `pixels` has `scale` times as many each way.
    pub fn with_scale(width: i32, height: i32, scale: u32) -> Self {
        let scale = scale.clamp(1, MAX_SCALE) as i32;
        let limit = MAX_SIDE / scale;
        let (width, height) = (width.clamp(0, limit), height.clamp(0, limit));
        Canvas {
            width,
            height,
            scale,
            pixels: vec![0; (width * scale) as usize * (height * scale) as usize],
            clip: Rect::new(0, 0, width, height),
            smooth: false,
            backdrop: Arc::default(),
            previews: Previews::default(),
        }
    }

    /// Starts a new picture: from now on shapes look like the theme wants, on its wallpaper.
    pub fn begin(&mut self, theme: &Theme) {
        self.smooth = theme.look == Look::Smooth;
        self.backdrop = backdrop(theme, self.width, self.height, self.scale);
        self.pixels.copy_from_slice(&self.backdrop.wallpaper);
        self.clip = self.bounds();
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

    /// The screen pixels of a box, without what is clipped.
    fn on_screen(&self, rect: impl Into<FineRect>) -> Rect {
        let clip = FineRect::from(self.clip).to_pixels(self.scale);
        rect.into().to_pixels(self.scale).intersect(clip)
    }

    /// The rows of a box from [`Canvas::on_screen`], as slices of `pixels`, with their y.
    fn rows(&mut self, area: Rect) -> impl Iterator<Item = (i32, &mut [u32])> {
        let (left, right) = (area.x.max(0) as usize, area.right().max(0) as usize);
        self.pixels
            .chunks_exact_mut((self.width * self.scale).max(1) as usize)
            .enumerate()
            .skip(area.y.max(0) as usize)
            .take(if area.w > 0 { area.h as usize } else { 0 })
            .map(move |(y, row)| (y as i32, &mut row[left..right]))
    }

    pub fn set(&mut self, x: i32, y: i32, color: Color) {
        self.rect(Rect::new(x, y, 1, 1), color);
    }

    pub fn rect(&mut self, rect: impl Into<FineRect>, color: Color) {
        let area = self.on_screen(rect);
        for (_, row) in self.rows(area) {
            row.fill(color.0);
        }
    }

    /// The thickness of a `line` pixels thick outline. In Smooth themes it is about two thirds
    /// of that, but never less than a screen pixel.
    pub fn hair(&self, line: f32) -> f32 {
        if self.smooth {
            (self.scale as f32 * line * 0.67).floor().max(1.0) / self.scale as f32
        } else {
            line
        }
    }

    /// A thin line: a box that is one pixel high or wide.
    pub fn rule(&mut self, rect: Rect, color: Color) {
        let mut line = FineRect::from(rect);
        if rect.h == 1 {
            line.h = self.hair(1.0);
        } else {
            line.w = self.hair(1.0);
        }
        self.rect(line, color);
    }

    /// A box with round corners. In Pixel themes 4 is the largest radius.
    pub fn round(&mut self, rect: Rect, radius: i32, color: Color) {
        if self.smooth {
            self.fill_round(rect, radius as f32, Fill::solid(color));
        } else {
            self.stepped(rect, radius, color, true);
        }
    }

    /// Rounded at the top only, for title bars. Pixel themes only.
    pub fn round_top(&mut self, rect: Rect, radius: i32, color: Color) {
        self.stepped(rect, radius, color, false);
    }

    fn stepped(&mut self, rect: Rect, radius: i32, color: Color, bottom_too: bool) {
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
        let (area, scale) = (self.on_screen(rect), self.scale);
        for (y, row) in self.rows(area) {
            for (x, pixel) in (area.x..).zip(row) {
                *pixel = if (x / scale + y / scale) & 1 == 0 { even.0 } else { odd.0 };
            }
        }
    }

    /// Makes everything look switched off: Pixel themes black out every second pixel, Smooth
    /// themes put a dark veil on top.
    pub fn dim(&mut self, rect: Rect) {
        let (area, scale, smooth) = (self.on_screen(rect), self.scale, self.smooth);
        for (y, row) in self.rows(area) {
            if smooth {
                row.iter_mut().for_each(|pixel| *pixel = mix(*pixel, 0, 115));
                continue;
            }
            let skipped = (area.x / scale + y / scale + 1) & 1;
            for block in row.chunks_mut(scale as usize).skip(skipped as usize).step_by(2) {
                block.fill(0);
            }
        }
    }

    /// A dotted outline: two pixels on, one off, all the way around. Pixel themes only.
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

    /// A picture of `width` pixels per row. Missing pixels stay as they are.
    pub fn bitmap(&mut self, rect: Rect, width: u32, picture: &[u32]) {
        let (area, scale) = (self.on_screen(rect), self.scale);
        let width = width.max(1) as usize;
        for (y, row) in self.rows(area) {
            let from = (y / scale - rect.y) as usize * width;
            let line = picture.get(from..).unwrap_or_default();
            let line = &line[..line.len().min(width)];
            for (x, pixel) in (area.x..).zip(row) {
                if let Some(color) = line.get((x / scale - rect.x) as usize) {
                    *pixel = color & 0xff_ffff;
                }
            }
        }
    }

    /// Diagonal stripes, 6 pixels wide.
    pub fn stripes(&mut self, rect: impl Into<FineRect>, first: Color, second: Color) {
        let rect = rect.into();
        let (corner, area) = (rect.to_pixels(self.scale), self.on_screen(rect));
        let (scale, smooth) = (self.scale, self.smooth);
        let wide = 6 * scale;
        for (y, row) in self.rows(area) {
            for (x, pixel) in (area.x..).zip(row) {
                let (across, down) = (x - corner.x, y - corner.y);
                *pixel = if smooth {
                    let along = (across + down) % (wide * 2);
                    // The pixel on the edge between two stripes is half of each.
                    let edge = if along % wide == 0 { 128 } else { 256 };
                    let (stripe, other) =
                        if along < wide { (first, second) } else { (second, first) };
                    mix(other.0, stripe.0, edge)
                } else if (across / scale + down / scale) % 12 < 6 {
                    first.0
                } else {
                    second.0
                };
            }
        }
    }

    /// The canvas as a PNG file.
    pub fn to_png(&self) -> Result<Vec<u8>, OsError> {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 3);
        for pixel in &self.pixels {
            let [_, r, g, b] = pixel.to_be_bytes();
            bytes.extend([r, g, b]);
        }
        let mut file = Vec::new();
        let (width, height) = (self.width * self.scale, self.height * self.scale);
        let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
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
mod tests;

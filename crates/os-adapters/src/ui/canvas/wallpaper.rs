//! The desktop background.

use std::cell::RefCell;
use std::sync::Arc;

use os_core::Theme;
use os_core::theme::{Color, Look, Wallpaper, WallpaperKind};

use super::color::{mix, percent};

/// Where the clouds of a mesh are, as shares of the screen: one for each color after the first.
const CLOUDS: [(f32, f32); 3] = [(0.12, 0.08), (0.95, 0.3), (0.45, 1.05)];
/// Smooth wallpapers are worked out at every eighth pixel and blended between.
const CELL: usize = 8;

type Rgb = [f32; 3];

/// What is behind all windows, at screen resolution.
#[derive(Default)]
pub struct Backdrop {
    pub wallpaper: Vec<u32>,
    /// The wallpaper seen through the glass of windows. Empty in themes without glass. Windows
    /// cover most of the screen, so it saves time to have it ready.
    pub through_glass: Vec<u32>,
    pub glass_color: u32,
    pub glass: u8,
}

impl Backdrop {
    fn new(theme: &Theme, width: i32, height: i32, scale: i32) -> Self {
        let wallpaper = draw(&theme.wallpaper, width * scale, height * scale, scale);
        let (glass_color, glass) = (theme.colors.face.0, theme.glass);
        let through_glass = if theme.look == Look::Smooth && glass < 100 {
            let amount = percent(glass);
            wallpaper.iter().map(|pixel| mix(*pixel, glass_color, amount)).collect()
        } else {
            Vec::new()
        };
        Backdrop { wallpaper, through_glass, glass_color, glass }
    }
}

/// The background of a screen of `width` by `height` logical pixels. The last one is kept, so
/// that only a new theme or size costs time.
pub fn backdrop(theme: &Theme, width: i32, height: i32, scale: i32) -> Arc<Backdrop> {
    type Last = (Theme, [i32; 3], Arc<Backdrop>);
    thread_local! {
        static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    }
    let size = [width, height, scale];
    LAST.with_borrow_mut(|last| {
        if let Some((known, known_size, backdrop)) = last
            && known == theme
            && *known_size == size
        {
            return backdrop.clone();
        }
        let backdrop = Arc::new(Backdrop::new(theme, width, height, scale));
        *last = Some((theme.clone(), size, backdrop.clone()));
        backdrop
    })
}

fn draw(wallpaper: &Wallpaper, width: i32, height: i32, scale: i32) -> Vec<u32> {
    let colors = &wallpaper.colors;
    let first = colors.first().copied().unwrap_or(Color(0));
    let second = colors.get(1).copied().unwrap_or(first);
    let (columns, rows) = (width as usize, height as usize);
    let (w, h) = (width as f32, height as f32);
    match wallpaper.kind {
        WallpaperKind::Solid => vec![first.0; columns * rows],
        WallpaperKind::Dither => (0..height)
            .flat_map(|y| (0..width).map(move |x| (x / scale + y / scale) & 1))
            .map(|odd| if odd == 0 { first.0 } else { second.0 })
            .collect(),
        WallpaperKind::Gradient => {
            blended(columns, rows, |x, y| toward(rgb(first), rgb(second), (x / w + y / h) / 2.0))
        }
        WallpaperKind::Mesh => {
            let reach = w.max(h * 1.2) * 0.42;
            let clouds: Vec<_> =
                colors.iter().skip(1).map(|color| rgb(*color)).zip(CLOUDS).collect();
            blended(columns, rows, |x, y| {
                clouds.iter().fold(rgb(first), |color, (cloud, (cloud_x, cloud_y))| {
                    let (dx, dy) = ((x - cloud_x * w) / reach, (y - cloud_y * h) / reach);
                    toward(color, *cloud, (-1.6 * (dx * dx + dy * dy)).exp())
                })
            })
        }
    }
}

fn rgb(color: Color) -> Rgb {
    let [_, r, g, b] = color.0.to_be_bytes();
    [r, g, b].map(f32::from)
}

fn toward(from: Rgb, to: Rgb, share: f32) -> Rgb {
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * share)
}

/// Calls `color_at` at the corners of [`CELL`]s and blends between them. A pattern of less than
/// one step of brightness hides the bands that slow changes of color would show.
fn blended(columns: usize, rows: usize, color_at: impl Fn(f32, f32) -> Rgb) -> Vec<u32> {
    let row_of_corners = |row: usize| -> Vec<Rgb> {
        let corners = 0..columns / CELL + 2;
        corners.map(|column| color_at((column * CELL) as f32, (row * CELL) as f32)).collect()
    };
    let mut pixels = Vec::with_capacity(columns * rows);
    let (mut above, mut below) = (Vec::new(), row_of_corners(0));
    for y in 0..rows {
        if y % CELL == 0 {
            above = std::mem::replace(&mut below, row_of_corners(y / CELL + 1));
        }
        let down = (y % CELL) as f32 / CELL as f32;
        let edge: Vec<Rgb> = above.iter().zip(&below).map(|(a, b)| toward(*a, *b, down)).collect();
        pixels.extend((0..columns).map(|x| {
            let across = (x % CELL) as f32 / CELL as f32;
            let noise = ((x * 7 + y * 13) % 8) as f32 / 8.0;
            let [r, g, b] = toward(edge[x / CELL], edge[x / CELL + 1], across)
                .map(|channel| (channel + noise).min(255.0) as u32);
            r << 16 | g << 8 | b
        }));
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_goes_from_corner_to_corner() {
        let gradient = Wallpaper {
            kind: WallpaperKind::Gradient,
            colors: vec![Color(0x00_00_00), Color(0xff_80_00)],
        };
        let pixels = draw(&gradient, 200, 120, 2);
        assert_eq!(pixels.len(), 200 * 120);
        assert!(pixels[0] >> 16 < 3);
        assert!(pixels[200 * 120 - 1] >> 16 > 0xf8);
    }

    #[test]
    fn a_theme_without_wallpaper_colors_is_black() {
        for kind in [WallpaperKind::Solid, WallpaperKind::Dither, WallpaperKind::Mesh] {
            let pixels = draw(&Wallpaper { kind, colors: Vec::new() }, 9, 9, 1);
            assert!(pixels.iter().all(|pixel| *pixel == 0));
        }
    }
}

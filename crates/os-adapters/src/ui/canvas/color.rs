//! Mixing colors: how a shape is painted over what is behind it.

use os_core::theme::Color;

use super::wallpaper::Backdrop;

/// `amount` parts of 256 of `b`, the rest of `a`. Red and blue share one multiplication.
#[inline]
pub fn mix(a: u32, b: u32, amount: u32) -> u32 {
    let blend = |a: u32, b: u32, half: u32| {
        (a << 8).wrapping_add(b.wrapping_sub(a).wrapping_mul(amount)).wrapping_add(half) >> 8
    };
    let red_blue = blend(a & 0xff_00ff, b & 0xff_00ff, 0x80_0080) & 0xff_00ff;
    let green = blend((a >> 8) & 0xff, (b >> 8) & 0xff, 0x80) & 0xff;
    red_blue | green << 8
}

/// A share from 0 to 1, for [`mix`].
pub fn parts_of_256(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 256.0).round() as u32
}

/// The same for a share in percent.
pub fn percent(share: u8) -> u32 {
    parts_of_256(f32::from(share) / 100.0)
}

/// How the inside of a shape is painted.
#[derive(Debug, Clone, Copy)]
pub struct Fill {
    pub color: Color,
    /// From 0 to 1, over whatever is behind.
    pub alpha: f32,
    /// Percent of the color. The rest is the wallpaper at the same place, not what is behind.
    pub glass: u8,
    /// Percent of white added at the top, fading to none at the bottom.
    pub sheen: u8,
}

impl Fill {
    pub fn solid(color: Color) -> Self {
        Fill { color, alpha: 1.0, glass: 100, sheen: 0 }
    }
}

/// The color of one row of a shape.
pub struct Paint<'b> {
    color: u32,
    alpha: f32,
    /// The parts of 256 of `color`, when the wallpaper shows through.
    glass: Option<u32>,
    wallpaper: &'b [u32],
    /// The finished mix of both, when there is one.
    through_glass: Option<&'b [u32]>,
}

impl<'b> Paint<'b> {
    /// `down` is how far down the shape the row is, from 0 to 1. `start` is the index of its
    /// first pixel.
    pub fn new(fill: &Fill, down: f32, backdrop: &'b Backdrop, start: usize) -> Self {
        let mut color = fill.color.0;
        if fill.sheen > 0 {
            let white = f32::from(fill.sheen) / 100.0 * (1.0 - down);
            color = mix(color, 0xff_ffff, parts_of_256(white));
        }
        let is_ready = fill.glass == backdrop.glass && color == backdrop.glass_color;
        Paint {
            color,
            alpha: fill.alpha,
            glass: (fill.glass < 100).then(|| percent(fill.glass)),
            wallpaper: backdrop.wallpaper.get(start..).unwrap_or_default(),
            through_glass: backdrop.through_glass.get(start..).filter(|_| is_ready),
        }
    }

    /// Paints pixels that are all covered by the same share. `first` is their place in the row.
    pub fn over(&self, pixels: &mut [u32], first: usize, covered: f32) {
        let amount = parts_of_256(covered * self.alpha);
        let color = self.color;
        match (self.glass, self.through_glass) {
            (Some(_), Some(ready)) if amount == 256 => {
                pixels.copy_from_slice(&ready[first..first + pixels.len()]);
            }
            (Some(glass), _) => {
                let behind = self.wallpaper.get(first..).unwrap_or_default();
                for (pixel, wall) in pixels.iter_mut().zip(behind) {
                    *pixel = mix(*pixel, mix(*wall, color, glass), amount);
                }
            }
            (None, _) if amount == 256 => pixels.fill(color),
            (None, _) => pixels.iter_mut().for_each(|pixel| *pixel = mix(*pixel, color, amount)),
        }
    }
}

//! Which scale suits a monitor, how large the window opens on it, and the way from the sheet to the screen.

use std::num::NonZeroU32;

use os_core::display::suited_scale;
use softbuffer::{Buffer, SoftBufferError};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::ui::Sheet;

/// Linux often says 1 because nobody set anything, and then the number of pixels says more.
const KNOWS_SCALE: bool = cfg!(any(windows, target_os = "macos"));

/// The scale in percent for a monitor, whose width and height may be unknown. `said` is what the
/// computer says that a window there should have.
pub fn suited(monitor: Option<(u32, u32)>, said: f64) -> u16 {
    let said = (KNOWS_SCALE || said > 1.0 || monitor.is_none()).then_some(said);
    suited_scale(monitor.unwrap_or_default(), said)
}

/// How large the window opens, in real pixels: most of the monitor, but not less than `least`,
/// which is in logical pixels. No logical pixel at the edge is cut off.
pub fn window_size(least: (u32, u32), scale: u16, monitor: Option<(u32, u32)>) -> (u32, u32) {
    let length = |least: u32, monitor: Option<u32>| {
        let least = scaled(least, scale);
        let length = monitor.map_or(least, |monitor| (monitor / 5 * 4).max(least).min(monitor));
        scaled(length * 100 / u32::from(scale), scale).max(1)
    };
    (length(least.0, monitor.map(|it| it.0)), length(least.1, monitor.map(|it| it.1)))
}

/// Logical pixels in real ones.
pub fn scaled(length: u32, scale: u16) -> u32 {
    length * u32::from(scale) / 100
}

/// Shows the sheet on a window of this size: only what the last drawing changed, or all of it when `is_lost` says
/// that the window doesn't have the picture before that.
pub fn present<D: HasDisplayHandle, W: HasWindowHandle>(
    sheet: &Sheet,
    mut buffer: Buffer<'_, D, W>,
    (width, height): (NonZeroU32, NonZeroU32),
    is_lost: bool,
) -> Result<(), SoftBufferError> {
    let (width, height) = (width.get() as usize, height.get() as usize);
    // Only some systems keep the last picture.
    if is_lost || buffer.age() != 1 {
        copy(sheet.pixels(), sheet.row(), &mut buffer, width, [0, 0, width, height]);
        return buffer.present();
    }
    let mut changed = Vec::new();
    for part in sheet.changed_parts() {
        copy(sheet.pixels(), sheet.row(), &mut buffer, width, part);
        let [left, top, right, bottom] = part;
        let length = |from: usize, to: usize| NonZeroU32::new(to.saturating_sub(from) as u32);
        if let (Some(width), Some(height)) =
            (length(left, right.min(width)), length(top, bottom.min(height)))
        {
            changed.push(softbuffer::Rect { x: left as u32, y: top as u32, width, height });
        }
    }
    buffer.present_with_damage(&changed)
}

/// Copies a part of the picture, whose rows have `row` pixels of four bytes, to the screen. `target` has
/// rows of `width` real pixels. The part is left, top, right and bottom. When the window is not a whole number of
/// logical pixels large, the picture is a little larger, and what does not fit is cut off.
fn copy(picture: &[u8], row: usize, target: &mut [u32], width: usize, part: [usize; 4]) {
    let [left, top, right, bottom] = part;
    let right = right.min(row).min(width);
    let rows = picture.chunks_exact(row.max(1) * 4).zip(target.chunks_mut(width));
    for (row, target) in rows.take(bottom).skip(top) {
        let colors = &row.as_chunks::<4>().0[left.min(right)..right];
        for (color, target) in colors.iter().zip(&mut target[left.min(right)..right]) {
            *target = u32::from_be_bytes(*color) >> 8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_monitor_that_says_nothing_is_judged_by_its_pixels() {
        assert_eq!(suited(None, 1.0), 100);
        assert_eq!(suited(None, 2.0), 200);
        assert_eq!(suited(Some((3840, 2160)), 1.5), 150);
        let guessed = if KNOWS_SCALE { 100 } else { 200 };
        assert_eq!(suited(Some((3840, 2160)), 1.0), guessed);
    }

    #[test]
    fn the_window_opens_on_most_of_the_screen() {
        let size = |scale, monitor| window_size((640, 400), scale, Some(monitor));
        assert_eq!(size(100, (1280, 800)), (1024, 640));
        assert_eq!(size(200, (1920, 1080)), (1536, 864));
        assert_eq!(size(400, (3840, 2160)), (3072, 1728));
        assert_eq!(size(100, (700, 420)), (640, 400), "at least this much");
        assert_eq!(size(300, (1280, 800)), (1278, 798), "never larger than the screen");
        assert_eq!(size(125, (2560, 1440)), (2047, 1151));
        assert_eq!(window_size((640, 400), 200, None), (1280, 800));
    }

    #[test]
    fn what_does_not_fit_is_cut_off() {
        let picture: Vec<u8> = (1..=4).flat_map(|red| [red, 0, 9, 255]).collect();
        let mut target = vec![0; 2];
        copy(&picture, 2, &mut target, 1, [0, 0, 2, 2]);
        assert_eq!(target, [0x01_0009, 0x03_0009]);
        copy(&picture, 2, &mut target, 1, [1, 0, 2, 2]);
        assert_eq!(target, [0x01_0009, 0x03_0009]);
    }

    #[test]
    fn a_part_leaves_the_rest_as_it_is() {
        let picture: Vec<u8> = (1..=9).flat_map(|blue| [0, 0, blue, 255]).collect();
        let mut target = vec![0; 9];
        copy(&picture, 3, &mut target, 3, [1, 1, 3, 2]);
        assert_eq!(target, [0, 0, 0, 0, 5, 6, 0, 0, 0]);
    }
}

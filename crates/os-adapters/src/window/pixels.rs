//! From logical pixels to real ones.

use crate::ui::Canvas;

/// On a screen with this many rows, a logical pixel is one real pixel. A 1080p screen has twice
/// as many, and a 4K screen four times.
const ROWS_PER_SCALE: u32 = 540;
const MAX_SCALE: u32 = 8;

/// How many real pixels wide a logical pixel is. `monitor` is its width and height, when known.
pub fn choose_scale(wanted: Option<u32>, monitor: Option<(u32, u32)>) -> u32 {
    let suitable = || monitor.map_or(2, |(width, height)| width.min(height) / ROWS_PER_SCALE);
    wanted.unwrap_or_else(suitable).clamp(1, MAX_SCALE)
}

/// Copies the canvas to the screen, with every pixel `scale` times as large. `target` has rows
/// of `width` real pixels. What does not fit at the right and at the bottom is cut off.
pub fn present(canvas: &Canvas, scale: usize, target: &mut [u32], width: usize) {
    let source_rows = canvas.pixels.chunks_exact(canvas.width.max(1) as usize);
    for (source, rows) in source_rows.zip(target.chunks_mut(width * scale)) {
        let (first, copies) = rows.split_at_mut(width);
        for (pixels, color) in first.chunks_mut(scale).zip(source) {
            pixels.fill(*color);
        }
        for copy in copies.chunks_exact_mut(width) {
            copy.copy_from_slice(first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_suits_the_screen_unless_somebody_chose_one() {
        let suited = |width, height| choose_scale(None, Some((width, height)));
        assert_eq!(suited(1366, 768), 1);
        assert_eq!(suited(1920, 1080), 2);
        assert_eq!(suited(1080, 1920), 2);
        assert_eq!(suited(3840, 2160), 4);
        assert_eq!(choose_scale(None, None), 2);
        assert_eq!(choose_scale(Some(3), Some((1920, 1080))), 3);
        assert_eq!(choose_scale(Some(0), None), 1);
    }

    #[test]
    fn pixels_are_enlarged_and_cut_off_at_the_edge() {
        let mut canvas = Canvas::new(2, 2);
        canvas.pixels = vec![1, 2, 3, 4];
        let mut target = vec![0; 3 * 3];
        present(&canvas, 2, &mut target, 3);
        assert_eq!(target, [1, 1, 2, 1, 1, 2, 3, 3, 4]);
    }
}

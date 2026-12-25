//! How large a logical pixel is, and the way from the sheet to the screen.

/// The least number of rows that the desktop needs. A logical pixel is two real ones on a screen
/// with twice as many rows, such as 2560 by 1440, and three on a 4K screen.
const ROWS_PER_SCALE: u32 = 720;
const MAX_SCALE: u32 = 8;

/// How many real pixels wide a logical pixel is. `monitor` is its width and height, when known.
pub fn choose_scale(wanted: Option<u32>, monitor: Option<(u32, u32)>) -> u32 {
    let suitable = || monitor.map_or(1, |(width, height)| width.min(height) / ROWS_PER_SCALE);
    wanted.unwrap_or_else(suitable).clamp(1, MAX_SCALE)
}

/// How large the window opens, in real pixels: most of the monitor, but not less than `least`,
/// which is in logical pixels. No logical pixel at the edge is cut off.
pub fn window_size(least: (u32, u32), scale: u32, monitor: Option<(u32, u32)>) -> (u32, u32) {
    let length = |least: u32, monitor: Option<u32>| {
        let least = least * scale;
        let length = monitor.map_or(least, |monitor| (monitor / 5 * 4).max(least).min(monitor));
        (length / scale).max(1) * scale
    };
    (length(least.0, monitor.map(|it| it.0)), length(least.1, monitor.map(|it| it.1)))
}

/// Copies the picture, whose rows have `row` pixels of four bytes, to the screen. `target` has
/// rows of `width` real pixels. When the window is not a whole number of logical pixels large, the
/// picture is a little larger, and what does not fit is cut off.
pub fn present(picture: &[u8], row: usize, target: &mut [u32], width: usize) {
    for (row, target) in picture.chunks_exact(row.max(1) * 4).zip(target.chunks_mut(width)) {
        for (color, target) in row.as_chunks::<4>().0.iter().zip(target) {
            *target = u32::from_be_bytes([0, color[0], color[1], color[2]]);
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
        assert_eq!(suited(1920, 1080), 1);
        assert_eq!(suited(1440, 2560), 2);
        assert_eq!(suited(3840, 2160), 3);
        assert_eq!(choose_scale(None, None), 1);
        assert_eq!(choose_scale(Some(3), Some((1920, 1080))), 3);
        assert_eq!(choose_scale(Some(0), None), 1);
    }

    #[test]
    fn the_window_opens_on_most_of_the_screen() {
        let size = |scale, monitor| window_size((640, 400), scale, Some(monitor));
        assert_eq!(size(1, (1280, 800)), (1024, 640));
        assert_eq!(size(2, (1920, 1080)), (1536, 864));
        assert_eq!(size(4, (3840, 2160)), (3072, 1728));
        assert_eq!(size(1, (700, 420)), (640, 400), "at least this much");
        assert_eq!(size(3, (1280, 800)), (1278, 798), "never larger than the screen");
        assert_eq!(window_size((640, 400), 2, None), (1280, 800));
    }

    #[test]
    fn what_does_not_fit_is_cut_off() {
        let picture: Vec<u8> = (1..=4).flat_map(|red| [red, 0, 9, 255]).collect();
        let mut target = vec![0; 2];
        present(&picture, 2, &mut target, 1);
        assert_eq!(target, [0x01_0009, 0x03_0009]);
    }
}

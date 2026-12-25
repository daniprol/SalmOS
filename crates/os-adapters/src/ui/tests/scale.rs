//! The same screen with one and with two screen pixels per logical pixel.

use os_core::{Desktop, Theme};

use super::{desktop_with, notes, question, window};
use crate::ui::themes::is_smooth;
use crate::ui::*;

const W: i32 = 300;
const H: i32 = 220;

fn pixels(desktop: &Desktop, theme: &Theme, scale: u32) -> Vec<u32> {
    let mut canvas = Canvas::with_scale(W, H, scale);
    paint(desktop, theme, &ViewState::default(), &mut canvas);
    canvas.pixels
}

fn desktop() -> Desktop {
    let back = window("back", [120, 60, 150, 100], serde_json::json!([]));
    let mut desktop = desktop_with(vec![back, notes()]);
    desktop.permission = Some(question("a.txt"));
    desktop
}

/// The four screen pixels of a logical pixel.
fn block(double: &[u32], index: usize) -> [u32; 4] {
    let width = W as usize;
    let corner = index / width * 2 * width * 2 + index % width * 2;
    [corner, corner + 1, corner + width * 2, corner + width * 2 + 1].map(|at| double[at])
}

#[test]
fn pixel_themes_draw_every_pixel_as_a_block() {
    for theme in Themes::built_in().all().iter().filter(|theme| !is_smooth(theme)) {
        let single = pixels(&desktop(), theme, 1);
        let double = pixels(&desktop(), theme, 2);
        let differs = (0..single.len()).find(|index| block(&double, *index) != [single[*index]; 4]);
        assert_eq!(differs, None, "{}", theme.id);
    }
}

#[test]
fn smooth_themes_keep_everything_in_its_place() {
    let gray = |pixel: u32| pixel.to_be_bytes()[1..].iter().map(|c| i64::from(*c)).sum::<i64>() / 3;
    for theme in Themes::built_in().all().iter().filter(|theme| is_smooth(theme)) {
        let single = pixels(&desktop(), theme, 1);
        let double = pixels(&desktop(), theme, 2);
        // Only edges and letters may differ a little.
        let far_off = (0..single.len()).filter(|index| {
            let average = block(&double, *index).map(gray).iter().sum::<i64>() / 4;
            (average - gray(single[*index])).abs() > 100
        });
        assert!(far_off.count() < single.len() / 100, "{}", theme.id);
    }
}

#[test]
fn glass_shows_the_wallpaper_and_the_question_is_solid() {
    let aurora = Themes::built_in().find("aurora").clone();
    let middle = |desktop: &Desktop, title: (i32, i32)| {
        pixels(desktop, &aurora, 1)[(title.1 * W + title.0) as usize]
    };
    let mut desktop = desktop_with(vec![window("w", [20, 40, 200, 100], serde_json::json!([]))]);
    let through = middle(&desktop, (150, 100));
    assert_ne!(through, aurora.colors.face.0);
    assert_ne!(through, middle(&desktop, (40, 100)), "the wallpaper has many colors");

    desktop.permission = Some(question("a.txt"));
    let layout = layout_desktop(&desktop, &aurora, &ViewState::default(), W, H);
    let frame = layout.permission[0].rect;
    assert_eq!(middle(&desktop, (frame.x + 4, frame.bottom() - 20)), aurora.colors.face.0);
}

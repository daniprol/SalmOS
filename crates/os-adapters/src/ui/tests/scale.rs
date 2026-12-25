//! The same screen with one and with two screen pixels per logical pixel.

use os_core::Desktop;

use super::{Picture, desktop_with, notes, question, window};
use crate::ui::*;

const W: i32 = 520;
const H: i32 = 360;

fn picture(desktop: &Desktop, theme: &str, scale: u32) -> Picture {
    Picture::new(desktop, theme, &ViewState::default(), (W, H), scale)
}

fn desktop() -> Desktop {
    let back = window("back", [220, 60, 250, 200], serde_json::json!([]));
    let mut desktop = desktop_with(vec![back, notes()]);
    desktop.permission = Some(question("a.txt"));
    desktop
}

#[test]
fn everything_keeps_its_place_on_a_sharper_screen() {
    let gray = |color: u32| color.to_be_bytes()[1..].iter().map(|c| i64::from(*c)).sum::<i64>() / 3;
    for theme in Themes::built_in().all() {
        let single = picture(&desktop(), &theme.id, 1);
        let double = picture(&desktop(), &theme.id, 2);
        let average = |x: i32, y: i32| {
            let corner = (y * 2) as usize * double.sheet.row() + (x * 2) as usize;
            let row = double.sheet.row();
            let at = [corner, corner + 1, corner + row, corner + row + 1];
            let pixel = |at: usize| {
                let color = &double.sheet.pixels()[at * 4..at * 4 + 3];
                color.iter().map(|part| i64::from(*part)).sum::<i64>() / 3
            };
            at.map(pixel).iter().sum::<i64>() / 4
        };
        // Only edges and letters may differ a little.
        let places = (0..H).flat_map(|y| (0..W).map(move |x| (x, y)));
        let far_off = places
            .filter(|(x, y)| (average(*x, *y) - gray(single.at(*x, *y))).abs() > 100)
            .count();
        assert!(far_off < (W * H / 50) as usize, "{} {far_off}", theme.id);
    }
}

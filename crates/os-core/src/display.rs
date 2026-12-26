//! How large everything is on the screen: the scale of the whole desktop, and the sizes of its parts.
//!
//! The scale says how many real pixels a logical pixel has, so all of the desktop gets larger and less
//! fits on it. The sizes change one kind of thing, such as the letters, and what is around it makes
//! room. Both are percents, and 100 is the usual one. See [`crate::Settings`].

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::language::to_translate;

/// The scales to choose from, and the steps of `os.scale`.
pub const SCALES: [u16; 10] = [100, 125, 150, 175, 200, 225, 250, 300, 350, 400];
/// Only `--scale` goes further than the list.
const MOST_SCALE: u16 = 800;
/// The least room for the desktop in logical pixels. With less, a person could not reach the settings to
/// go back.
pub const LEAST_ROOM: (u32, u32) = (960, 600);
/// The rows of a screen on which the usual sizes are right, as on most computers.
const USUAL_ROWS: u32 = 1080;
/// The least and the largest size of a part.
const RANGE: (u16, u16) = (75, 200);

/// The sizes of the parts, which the person chooses in the settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sizes {
    pub text: u16,
    /// The letters of the terminal and of code.
    pub code: u16,
    /// The small ones in lists, menus and buttons.
    pub icons: u16,
    /// Those on the desktop and in the dock.
    pub desktop_icons: u16,
    /// Buttons, fields, rows, titles and scroll bars.
    pub controls: u16,
    pub spacing: u16,
    pub taskbar: u16,
}

impl Default for Sizes {
    fn default() -> Self {
        Sizes::all(100)
    }
}

/// One of the [`Sizes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SizePart {
    /// The name of its field.
    pub key: &'static str,
    /// For people, in English.
    pub name: &'static str,
    /// What the settings offer.
    pub steps: &'static [u16],
}

const STEPS: &[u16] = &[80, 90, 100, 110, 125, 150];

const fn part(key: &'static str, name: &'static str, steps: &'static [u16]) -> SizePart {
    SizePart { key, name, steps }
}

pub const PARTS: [SizePart; 7] = [
    part("text", to_translate("Text"), STEPS),
    part("code", to_translate("Terminal and code"), STEPS),
    part("icons", to_translate("Small icons"), STEPS),
    part("desktop_icons", to_translate("Desktop icons"), &[75, 100, 125, 150, 200]),
    part("controls", to_translate("Buttons and rows"), STEPS),
    part("spacing", to_translate("Space between things"), STEPS),
    part("taskbar", to_translate("Taskbar"), STEPS),
];

impl Sizes {
    pub fn all(percent: u16) -> Sizes {
        Sizes {
            text: percent,
            code: percent,
            icons: percent,
            desktop_icons: percent,
            controls: percent,
            spacing: percent,
            taskbar: percent,
        }
    }

    pub fn is_usual(&self) -> bool {
        *self == Sizes::default()
    }

    /// The size of a part, by its key.
    pub fn of(&self, key: &str) -> Option<u16> {
        Some(match key {
            "text" => self.text,
            "code" => self.code,
            "icons" => self.icons,
            "desktop_icons" => self.desktop_icons,
            "controls" => self.controls,
            "spacing" => self.spacing,
            "taskbar" => self.taskbar,
            _ => return None,
        })
    }

    /// Fails when a part would be too small to read, or so large that nothing has room.
    pub fn check(&self) -> Result<(), OsError> {
        let (least, most) = RANGE;
        let is_wrong = |it: &&SizePart| !(least..=most).contains(&self.of(it.key).unwrap_or(0));
        match PARTS.iter().find(is_wrong) {
            Some(SizePart { key, .. }) => Err(OsError::Invalid(format!(
                "`sizes.{key}` is a percent from {least} to {most}, and 100 is the usual one"
            ))),
            None => Ok(()),
        }
    }

    /// The size as a factor. Somebody else's computer can send anything.
    pub fn factor(percent: u16) -> f32 {
        f32::from(percent.clamp(RANGE.0, RANGE.1)) / 100.0
    }

    /// How much wider and higher a new window opens, so that as much fits in it as usual.
    pub fn window_factors(&self) -> (f32, f32) {
        let (text, controls) = (Sizes::factor(self.text), Sizes::factor(self.controls));
        (text.max(1.0), text.max(controls).max(1.0))
    }
}

/// Fails when the whole desktop would be too small or too large.
pub fn check_scale(scale: Option<u16>) -> Result<(), OsError> {
    match scale {
        Some(scale) if !(100..=MOST_SCALE).contains(&scale) => Err(OsError::Invalid(format!(
            "`scale` is a percent from 100 to {MOST_SCALE}, or null for the one that suits the screen"
        ))),
        _ => Ok(()),
    }
}

/// The screen or the window that the desktop is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Display {
    /// The real pixels.
    pub pixels: (u32, u32),
    /// The scale in use, in percent.
    pub scale: u16,
    /// The scale that suits the screen, for people who chose none.
    pub suited: u16,
    /// With a larger scale, the least room for the desktop would not fit on the screen.
    pub most: u16,
}

impl Default for Display {
    fn default() -> Self {
        Display { pixels: (1280, 720), scale: 100, suited: 100, most: 100 }
    }
}

impl Display {
    /// `screen` is what `pixels` can grow to: the monitor of a window. `wanted` is the choice of the
    /// person, if any.
    pub fn new(pixels: (u32, u32), screen: (u32, u32), suited: u16, wanted: Option<u16>) -> Self {
        let most = |length: u32, least: u32| length * 100 / least;
        let most = most(screen.0.max(pixels.0), LEAST_ROOM.0)
            .min(most(screen.1.max(pixels.1), LEAST_ROOM.1))
            .clamp(100, MOST_SCALE.into()) as u16;
        let suited = suited.clamp(100, most);
        Display { pixels, scale: wanted.unwrap_or(suited).clamp(100, most), suited, most }
    }

    /// Real pixels per logical pixel.
    pub fn factor(&self) -> f32 {
        f32::from(self.scale) / 100.0
    }

    /// The size of the desktop in logical pixels. The last one at an edge can be cut off.
    pub fn room(&self) -> (i32, i32) {
        self.room_at(self.scale)
    }

    pub fn room_at(&self, scale: u16) -> (i32, i32) {
        let room = |pixels: u32| (pixels * 100).div_ceil(u32::from(scale).max(1)) as i32;
        (room(self.pixels.0), room(self.pixels.1))
    }

    /// The scales to choose from on this screen.
    pub fn choices(&self) -> impl Iterator<Item = u16> {
        let most = self.most;
        SCALES.into_iter().filter(move |scale| *scale <= most)
    }

    /// The next scale that is larger, or smaller when `step` is negative. `None` when there is none.
    pub fn next_scale(&self, step: i64) -> Option<u16> {
        match step {
            1.. => self.choices().find(|scale| *scale > self.scale),
            _ => self.choices().filter(|scale| *scale < self.scale).last(),
        }
    }
}

/// The scale that suits a monitor. Computers say how large everything should be, but not all of them:
/// then it follows from the number of pixels.
pub fn suited_scale(screen: (u32, u32), said: Option<f64>) -> u16 {
    let rows = screen.0.min(screen.1);
    let exact = said.unwrap_or(f64::from(rows) / f64::from(USUAL_ROWS)) * 100.0;
    let distance = |scale: &u16| (f64::from(*scale) - exact).abs() as u32;
    SCALES.into_iter().min_by_key(distance).unwrap_or(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_common_screen_has_a_scale_that_suits_it() {
        for (screen, scale, room) in [
            ((1280, 720), 100, (1280, 720)),
            ((1366, 768), 100, (1366, 768)),
            ((1920, 1080), 100, (1920, 1080)),
            ((2560, 1440), 125, (2048, 1152)),
            ((3840, 2160), 200, (1920, 1080)),
            ((2160, 3840), 200, (1080, 1920)),
            ((5120, 2880), 250, (2048, 1152)),
        ] {
            let display = Display::new(screen, screen, suited_scale(screen, None), None);
            assert_eq!((display.scale, display.room()), (scale, room), "{screen:?}");
        }
        assert_eq!(suited_scale((2560, 1600), Some(1.5)), 150, "the computer knows better");
        assert_eq!(suited_scale((2560, 1600), Some(1.7)), 175);
    }

    #[test]
    fn a_scale_always_leaves_room_to_reach_the_settings() {
        let hd = Display::new((1920, 1080), (1920, 1080), 100, Some(400));
        assert_eq!((hd.scale, hd.most), (180, 180));
        assert!(hd.room().0 >= 960 && hd.room().1 >= 600);
        assert_eq!(hd.choices().collect::<Vec<_>>(), [100, 125, 150, 175]);
        let small = Display::new((800, 500), (800, 500), 200, None);
        assert_eq!((small.scale, small.room()), (100, (800, 500)));
        let window = Display::new((1000, 700), (3840, 2160), 200, None);
        assert_eq!((window.scale, window.most), (200, 360), "a window can grow");
    }

    #[test]
    fn steps_go_through_the_list_and_stop_at_its_ends() {
        let at = |wanted| Display::new((3840, 2160), (3840, 2160), 200, Some(wanted));
        assert_eq!((at(200).next_scale(1), at(200).next_scale(-1)), (Some(225), Some(175)));
        assert_eq!((at(160).next_scale(1), at(160).next_scale(-1)), (Some(175), Some(150)));
        assert_eq!((at(100).next_scale(-1), at(360).next_scale(1)), (None, None));
    }

    #[test]
    fn a_part_is_never_too_small_or_too_large() {
        for SizePart { key, steps, .. } in PARTS {
            for step in steps {
                let mut sizes = serde_json::json!(Sizes::default());
                sizes[key] = (*step).into();
                let sizes: Sizes = serde_json::from_value(sizes).unwrap();
                assert_eq!((sizes.of(key), sizes.check()), (Some(*step), Ok(())));
            }
        }
        let problem = Sizes { icons: 20, ..Sizes::default() }.check().unwrap_err().to_string();
        assert!(problem.contains("`sizes.icons` is a percent from 75 to 200"), "{problem}");
        assert_eq!((Sizes::factor(5000), Sizes::factor(0)), (2.0, 0.75));
        assert!(check_scale(Some(90)).is_err() && check_scale(None).is_ok());
    }
}

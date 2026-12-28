//! Pebbles from the river with a line icon on them.

use crate::canvas::*;
use crate::skin::*;
use crate::theme::Theme;
use crate::wall::{Pose, salmon, stone};

use super::{line, path, tool};

/// The color of a stone, and of the lines on it.
fn colors(name: &str) -> (u32, u32) {
    match name {
        "files" | "folder" => (0xff8d72, 0x4a160b),
        "notes" => (0xf3dcb2, 0x4b3712),
        "todo" | "home" => (0xa9d3c4, 0x123a38),
        "terminal" => (0x23514e, 0xeafaf5),
        "browser" | "picture" | "info" => (0x8fc3d6, 0x0f3342),
        "mail" => (0xf6c0b0, 0x54200f),
        "calculator" | "trash" => (0xcfd9d2, 0x23423f),
        "settings" => (0x7ea39b, 0x0c2a28),
        "history" => (0xb9cbe4, 0x1d3150),
        "showcase" => (0xf2c3d0, 0x5a1b30),
        "usage" => (0xc3dba6, 0x2a4110),
        "table" => (0xb5dfc0, 0x103a24),
        "activity" => (0x2f6f80, 0xeefafd),
        "schedule" => (0xf3a48c, 0x4a160b),
        "apps" => (0x9ad2ca, 0x0f3a36),
        "chat" => (0xd8c7e6, 0x3a2150),
        "warning" => (0xf6c863, 0x4a3300),
        "document" => (0xe9f0ed, 0x23423f),
        _ => (0x9fc9d0, 0x10363c),
    }
}

/// In rows, titles and the taskbar there is only room for the lines.
pub fn pebble_is_too_large(t: &Theme, size: f32) -> bool {
    size <= t.small_icon().max(t.icon).max(23.)
}

/// `sign` is the line icon. Where there is little room, only the lines are left.
pub fn pebble(c: &mut Canvas, t: &Theme, name: &str, sign: &str, x: f32, y: f32, size: f32) {
    if pebble_is_too_large(t, size) {
        return tool(c, t, sign, x, y, size, t.accent);
    }
    let (ground, ink) = colors(name);
    let number = name.bytes().fold(7u32, |sum, byte| sum * 31 % 997 + u32::from(byte));
    let (k, middle) = (size / 48., size / 2.);
    let edge = stone(number, 21.);
    c.path(&edge, x + middle + 0.5 * k, y + middle + 2.5 * k, k, &hex(0x1d4b47).alpha(16).into());
    c.path(&edge, x + middle, y + middle, k, &hex(ground).into());
    let light = stone(number, 17.6);
    c.path(&light, x + middle - k, y + middle - 2.4 * k, k, &WHITE.alpha(16).into());
    let lines = (size * 0.48).round();
    let at = ((size - lines) / 2.).round();
    c.stroke(&path(line(sign)), x + at, y + at, lines / 24., 1.9 * k, hex(ink));
}

/// The sign of SalmOS: a white salmon on a salmon pebble.
pub fn salmon_sign(c: &mut Canvas, x: f32, y: f32, size: f32) {
    let k = size / 48.;
    let middle = size / 2.;
    c.path(&stone(4, 22.5), x + middle, y + middle, k, &hex(0xff8066).into());
    let pose = Pose::new(&[(39., 13.), (31.5, 17.), (23., 26.), (13.5, 32.)], 1.4);
    swimming(c, &pose, x, y, k, WHITE, hex(0x7a2413));
}

/// The salmon alone, for a row or a title. `back` is the color behind it.
pub fn small_salmon(c: &mut Canvas, x: f32, y: f32, size: f32, ink: Rgba, back: Rgba) {
    let k = size / 48.;
    let pose = Pose::new(&[(46., 8.), (36., 14.), (21., 28.), (6., 39.)], 1.75);
    swimming(c, &pose, x, y, k, ink, back);
}

fn swimming(c: &mut Canvas, pose: &Pose, x: f32, y: f32, k: f32, ink: Rgba, eye: Rgba) {
    let fish = salmon(pose);
    for part in fish.fins.iter().chain([&fish.body]) {
        c.path(part, x, y, k, &ink.into());
    }
    let (eye_x, eye_y) = (x + fish.eye.0 * k, y + fish.eye.1 * k);
    let r = 1.6 * k;
    c.skin(rect(eye_x - r, eye_y - r, r * 2., r * 2.), &skin(eye, ink).round(r));
}

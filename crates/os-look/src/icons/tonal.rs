//! The same layers in white on a round ground, as Material does it.

use super::shapes::Ink::*;
use super::shapes::*;
use super::*;

/// A colored disc, or one color without it where there is little room.
pub fn tonal(c: &mut Canvas, icon: &Icon) {
    let Icon { name, x, y, size, k, .. } = *icon;
    let ls = layers(name);
    let r = rect(x, y, size, size);
    let ground = hex(ground_of(name));
    let on_disc = |i: Ink| match (name, i) {
        ("notes" | "document", Main) => WHITE.mix(ground, 0.3),
        ("notes" | "document", Mark) => ground.mix(WHITE, 0.25),
        ("notes" | "document", Paper) | ("notes", Spot | Deep) | ("history", Mark | Spot) => WHITE,
        ("terminal", Main) => WHITE.mix(ground, 0.32),
        ("terminal", Paper) | ("warning" | "activity", Dark) => ground,
        (_, Main | Dark) => WHITE,
        (_, Paper) => ground.mix(WHITE, 0.16),
        (_, Deep) => WHITE.mix(ground, 0.32),
        (_, Spot) => WHITE.mix(ground, 0.18),
        (_, Mark) => WHITE.mix(ground, 0.1),
    };
    if size >= 28. {
        c.skin(r, &skin(ground, WHITE).round(size / 2.).shade(drop(1., 3., 0., BLACK.alpha(25))));
        let s = size * 0.60;
        let (x, y, k) = (x + (size - s) / 2., y + (size - s) / 2., s / 48.);
        for l in ls {
            paint(c, l, x, y, k, on_disc(l.1), None)
        }
    } else {
        let alone = |i: Ink| match (name, i) {
            ("notes" | "document", Paper) => ground.mix(WHITE, 0.82),
            ("terminal" | "todo" | "history" | "activity" | "schedule", Dark) => {
                ground.mix(BLACK, 0.25)
            }
            ("browser", Spot) => WHITE.alpha(75),
            (_, Main) => ground,
            (_, Deep) => ground.mix(BLACK, 0.18),
            (_, Paper | Dark) => WHITE,
            (_, Spot) => ground.mix(WHITE, 0.35),
            (_, Mark) => ground.mix(WHITE, 0.3),
        };
        for l in ls {
            paint(c, l, x, y, k, alone(l.1), None)
        }
    }
}

fn ground_of(name: &str) -> u32 {
    match name {
        "files" | "document" => 0x1976d2,
        "notes" => 0xf57c00,
        "terminal" => 0x455a64,
        "browser" | "info" => 0x0288d1,
        "todo" => 0x388e3c,
        "calculator" => 0x5d4037,
        "settings" => 0x546e7a,
        "history" => 0x00796b,
        "showcase" => 0xc2185b,
        "usage" => 0x00838f,
        "table" => 0x2e7d32,
        "activity" => 0x512da8,
        "schedule" => 0xc62828,
        "apps" => 0x3949ab,
        "salmon" => 0xe64a3c,
        "folder" | "home" => 0x5f6368,
        "picture" => 0xd32f2f,
        "warning" => 0xed6c02,
        _ => 0x616161,
    }
}

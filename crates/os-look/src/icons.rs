//! Our own pictures for apps and files, drawn from a few layers on a 48 grid. Every theme gives the
//! same layers its own treatment: glossy, flat, inked, pixelled, on a tile, or as a line.

use std::cell::RefCell;
use std::collections::HashMap;

use vello_cpu::kurbo::{BezPath, Shape};

use crate::canvas::*;
use crate::lucide::line;
use crate::skin::*;
use crate::theme::{Icons, Theme};

#[derive(Clone, Copy, PartialEq)]
enum Ink {
    Main,
    Deep,
    Paper,
    Dark,
    Spot,
    Mark,
}
use Ink::*;
/// A path, what it is made of, and the width of its line (0 for a filled shape).
type Layer = (&'static str, Ink, f32);

pub const APPS: [&str; 9] = [
    "files",
    "notes",
    "terminal",
    "browser",
    "todo",
    "calculator",
    "settings",
    "history",
    "showcase",
];

/// The other pictures.
const THINGS: [&str; 8] =
    ["salmon", "folder", "home", "document", "picture", "trash", "info", "warning"];

/// True for the names that have a picture with colors, and not only lines.
pub fn is_picture(name: &str) -> bool {
    APPS.contains(&name) || THINGS.contains(&name)
}

fn layers(name: &str) -> &'static [Layer] {
    match name {
        "files" | "folder" => &[
            (
                "M5 12.5a3.5 3.5 0 0 1 3.5-3.5h9.2a3.5 3.5 0 0 1 2.6 1.2l2.4 2.8h16.8a3.5 3.5 0 0 1 3.5 3.5v19a3.5 3.5 0 0 1-3.5 3.5h-31a3.5 3.5 0 0 1-3.5-3.5z",
                Deep,
                0.,
            ),
            ("M9.5 16.5h29v12h-29z", Paper, 0.),
            (
                "M4.3 23a3 3 0 0 1 3-3.3h33.4a3 3 0 0 1 3 3.3l-1.2 13a3.4 3.4 0 0 1-3.4 3h-30.2a3.4 3.4 0 0 1-3.4-3z",
                Main,
                0.,
            ),
        ],
        "home" => &[
            ("M32.5 8h5.5v11h-5.5z", Deep, 0.),
            (
                "M9.5 22.5l14.5-13 14.5 13v17.500a2.500 2.500 0 0 1-2.500 2.500h-24a2.500 2.500 0 0 1-2.500-2.500z",
                Paper,
                0.,
            ),
            (
                "M19.500 42v-12a1.500 1.500 0 0 1 1.500-1.500h6a1.500 1.500 0 0 1 1.500 1.500v12z",
                Spot,
                0.,
            ),
            ("M5.500 24.500l18.500-16.500 18.500 16.500", Main, 5.),
        ],
        "notes" => &[
            (
                "M10.5 5.5h24a3.5 3.5 0 0 1 3.5 3.5v30a3.5 3.5 0 0 1-3.5 3.5h-24a3.5 3.5 0 0 1-3.5-3.5v-30a3.5 3.5 0 0 1 3.5-3.5z",
                Paper,
                0.,
            ),
            ("M7 9a3.5 3.5 0 0 1 3.5-3.5h24a3.5 3.5 0 0 1 3.5 3.5v5h-31z", Main, 0.),
            ("M12.5 20.5h20M12.5 26h13M12.5 31.5h8", Mark, 2.2),
            ("M24.6 33.6l13.6-14.2 5 4.8-13.6 14.2z", Spot, 0.),
            ("M24.6 33.6l5 4.8-6.8 2z", Dark, 0.),
            (
                "M38.2 19.4l1.9-2a2.4 2.4 0 0 1 3.4-.1l1.6 1.6a2.4 2.4 0 0 1 .1 3.4l-2 1.9z",
                Deep,
                0.,
            ),
        ],
        "terminal" => &[
            (
                "M8 7h32a4 4 0 0 1 4 4v26a4 4 0 0 1-4 4h-32a4 4 0 0 1-4-4v-26a4 4 0 0 1 4-4z",
                Dark,
                0.,
            ),
            ("M4 11a4 4 0 0 1 4-4h32a4 4 0 0 1 4 4v3.5h-40z", Main, 0.),
            ("M11.5 21l6.5 5.5-6.5 5.5", Paper, 3.2),
            ("M23 32.5h11", Paper, 3.2),
        ],
        "browser" => &[
            ("M24 4.5a19.5 19.5 0 1 0 0 39a19.5 19.5 0 1 0 0-39z", Main, 0.),
            (
                "M10.5 12.5c3-3.6 7.4-5.6 11.2-5.9c1.6 1.4 1.2 3.4-.8 4.3c-2.2 1-1.4 3.2-3.6 4.2c-1.8.8-1.2 3 .8 3c3 0 5 2 4.6 4.6c-.5 3-3.6 3.4-4 6.4c-.3 2.2-2.4 2.6-3.6.8c-1.5-2.3-.8-4.4-3-6c-2.3-1.6-4.7-2-5.4-3.4c.3-3 1.700-5.800 3.800-8z",
                Spot,
                0.,
            ),
            (
                "M29.500 7.700c5 1.700 8.900 5.200 11.100 9.700c-1.400 1.300-3.300.6-4.600 1.600c-1.400 1.100-3.400.4-4.400-1.200c-1-1.700-3.400-1.600-3.600-3.700c-.2-2.300 2-2.800 1.500-6.400zM30.500 24.500c2.800-1.600 6.800-.8 9.600 1.200c.9.6 1.700 1 2.200 1.200c-1.100 5.200-4.300 9.700-8.700 12.500c-1.800-1.100-1.500-3.300-1.300-5.200c.2-2-1.800-2.800-2.700-4.700c-.9-1.900-.7-4 .9-5z",
                Spot,
                0.,
            ),
        ],
        "todo" => &[
            (
                "M11.500 8h25a3.500 3.500 0 0 1 3.500 3.500v28a3.500 3.500 0 0 1-3.500 3.500h-25a3.500 3.500 0 0 1-3.500-3.500v-28a3.500 3.500 0 0 1 3.500-3.500z",
                Main,
                0.,
            ),
            ("M12.500 12.500h23v26h-23z", Paper, 0.),
            (
                "M18.500 5h11a1.500 1.500 0 0 1 1.500 1.500v5a1.500 1.500 0 0 1-1.500 1.500h-11a1.500 1.500 0 0 1-1.500-1.500v-5a1.500 1.500 0 0 1 1.500-1.500z",
                Dark,
                0.,
            ),
            ("M16 20.500l2.200 2.200 3.800-4.400M16 29.500l2.200 2.200 3.800-4.400", Spot, 2.8),
            ("M26 21h6M26 30h6", Mark, 2.4),
        ],
        "calculator" => &[
            (
                "M12.500 4.500h23a4 4 0 0 1 4 4v31a4 4 0 0 1-4 4h-23a4 4 0 0 1-4-4v-31a4 4 0 0 1 4-4z",
                Main,
                0.,
            ),
            ("M14 9.500h20v8h-20z", Paper, 0.),
            (
                "M14 22h4.500v4h-4.500zM21.700 22h4.500v4h-4.500zM14 29h4.500v4h-4.500zM21.700 29h4.500v4h-4.500zM14 36h4.500v3.500h-4.500zM21.700 36h4.500v3.500h-4.500z",
                Paper,
                0.,
            ),
            ("M29.500 22h4.500v4h-4.500zM29.500 29h4.500v10.500h-4.500z", Spot, 0.),
            ("M27 14.500h4.500", Mark, 2.2),
        ],
        "settings" => &[
            ("GEAR", Main, 0.),
            ("M24 16.500a7.500 7.500 0 1 0 0 15a7.500 7.500 0 1 0 0-15z", Paper, 0.),
            ("M24 20.500a3.500 3.500 0 1 0 0 7a3.500 3.500 0 1 0 0-7z", Deep, 0.),
        ],
        "history" => &[
            ("M24 5a19 19 0 1 0 0 38a19 19 0 1 0 0-38z", Main, 0.),
            ("M24 9.500a14.500 14.500 0 1 0 0 29a14.500 14.500 0 1 0 0-29z", Paper, 0.),
            ("M24 12.500v1.500M24 34v1.500M12.500 24h1.500M34 24h1.500", Mark, 2.),
            ("M24 16v8.500l6 3.800", Dark, 3.),
            ("M24 22.700a1.800 1.800 0 1 0 0 3.600a1.800 1.800 0 1 0 0-3.600z", Spot, 0.),
        ],
        "showcase" => &[
            (
                "M7.500 6h13a2.500 2.500 0 0 1 2.500 2.500v13a2.500 2.500 0 0 1-2.500 2.500h-13a2.500 2.500 0 0 1-2.500-2.500v-13a2.500 2.500 0 0 1 2.500-2.500z",
                Main,
                0.,
            ),
            ("M35 6a9 9 0 1 0 0 18a9 9 0 1 0 0-18z", Spot, 0.),
            ("M14 27.500l9.500 15h-19z", Deep, 0.),
            (
                "M28.500 28h13a2.500 2.500 0 0 1 2.500 2.500v9.500a2.500 2.500 0 0 1-2.500 2.500h-13a2.500 2.500 0 0 1-2.500-2.500v-9.500a2.500 2.500 0 0 1 2.500-2.500z",
                Paper,
                0.,
            ),
            ("M30.500 33h9M30.500 37.500h5.500", Mark, 2.2),
        ],
        "salmon" => &[
            ("M33 24l10.500-9.500c1.200 6 1.200 13 0 19z", Deep, 0.),
            ("M17 13.500c3-5 8-6.500 13-5.500c-.5 3-1.500 5.500-3 7.500z", Deep, 0.),
            (
                "M3 25c4.500-8 11.500-12.500 19-12.500c6.500 0 11.500 4.500 15 11.500c-3.500 7.500-8.500 12-15 12c-7.500 0-14.500-3.500-19-11z",
                Main,
                0.,
            ),
            (
                "M5.500 28.500c4.500 5 10.500 7.500 16.500 7.500c6.500 0 11.500-4.500 15-12c-8 5-20 7.500-31.500 4.500z",
                Paper,
                0.,
            ),
            ("M12.800 19.800a2.100 2.100 0 1 0 0 4.200a2.100 2.100 0 1 0 0-4.200z", Dark, 0.),
            ("M20 17.500c2 4 2 9 0 13", Deep, 1.8),
        ],
        "document" => &[
            ("M11 4.500h17l10 10v26a3 3 0 0 1-3 3h-24a3 3 0 0 1-3-3v-33a3 3 0 0 1 3-3z", Paper, 0.),
            ("M28 4.500l10 10h-8a2 2 0 0 1-2-2z", Main, 0.),
            ("M14.500 21h17M14.500 27h17M14.500 33h10", Mark, 2.2),
        ],
        "picture" => &[
            (
                "M8 8h32a3.500 3.500 0 0 1 3.500 3.500v25a3.500 3.500 0 0 1-3.500 3.500h-32a3.500 3.500 0 0 1-3.500-3.500v-25a3.500 3.500 0 0 1 3.500-3.500z",
                Paper,
                0.,
            ),
            ("M8 11.500h32v25h-32z", Main, 0.),
            ("M31.500 15a3.500 3.500 0 1 0 0 7a3.500 3.500 0 1 0 0-7z", Spot, 0.),
            ("M8 36.500v-6l9-9 9 9 5-4.500 9 8v2.500z", Deep, 0.),
        ],
        "trash" => &[
            (
                "M10.500 14h27l-2.200 26a3.500 3.500 0 0 1-3.500 3h-15.600a3.500 3.500 0 0 1-3.500-3z",
                Main,
                0.,
            ),
            (
                "M8.500 9h31a1.500 1.500 0 0 1 1.500 1.500v3.500h-34v-3.500a1.500 1.500 0 0 1 1.500-1.500z",
                Deep,
                0.,
            ),
            (
                "M19 9v-2.500a1.500 1.500 0 0 1 1.500-1.500h7a1.500 1.500 0 0 1 1.500 1.500v2.500",
                Dark,
                2.4,
            ),
            ("M18.500 20l.8 16M24 20v16M29.500 20l-.8 16", Paper, 2.2),
        ],
        "info" => &[
            ("M24 5a19 19 0 1 0 0 38a19 19 0 1 0 0-38z", Main, 0.),
            ("M24 22v11", Paper, 4.4),
            ("M24 14.800v.2", Paper, 5.),
        ],
        "warning" => &[
            (
                "M21 7.500a3.500 3.500 0 0 1 6 0l16.500 29a3.500 3.500 0 0 1-3 5.200h-33a3.500 3.500 0 0 1-3-5.200z",
                Main,
                0.,
            ),
            ("M24 17.500v11", Dark, 4.2),
            ("M24 35v.2", Dark, 4.8),
        ],
        _ => &[("M8 8h32v32h-32z", Main, 0.)],
    }
}

/// The colours of a picture: main, deep, spot.
fn hue(name: &str) -> (u32, u32, u32) {
    match name {
        "files" | "folder" => (0xffcf4a, 0xe09a1a, 0xffffff),
        "home" => (0xe0564c, 0x9c3b34, 0xa86f3d),
        "notes" => (0xff8f3a, 0xe05a5a, 0xffc83d),
        "terminal" => (0x5b6472, 0x2f3640, 0x7ee787),
        "browser" => (0x3d8ff0, 0x1c5fbf, 0x5cc85a),
        "todo" => (0xb97a45, 0x8a5527, 0x2faa55),
        "calculator" => (0x5d6b80, 0x3c4757, 0xff9a3c),
        "settings" => (0x8794a6, 0x56637a, 0x3d8ff0),
        "history" => (0x2fa6a0, 0x1c7772, 0xe5484d),
        "showcase" => (0xe8508a, 0x2f9e6e, 0x4a7df0),
        "salmon" => (0xff7f66, 0xe0533d, 0xffd2c4),
        "document" => (0xa9c3e6, 0x7f9cc4, 0x3d8ff0),
        "picture" => (0x7cc4f5, 0x3f9a5c, 0xffd23f),
        "trash" => (0x93a0b0, 0x6b7889, 0xffffff),
        "info" => (0x2f7de0, 0x1b58ad, 0xffffff),
        "warning" => (0xffc52e, 0xd99a00, 0x000000),
        _ => (0x888888, 0x555555, 0xffffff),
    }
}
fn tile(name: &str) -> (u32, u32) {
    // the ground of a Mac icon
    match name {
        "files" => (0x7cc7ff, 0x1f7de6),
        "notes" => (0xffffff, 0xe9e9ec),
        "terminal" => (0x5a5f68, 0x1d2026),
        "browser" => (0xffffff, 0xdfe6ee),
        "todo" => (0xffffff, 0xe8e8ec),
        "calculator" => (0x6a6e76, 0x33363c),
        "settings" => (0xe6e8ec, 0xa9afb8),
        "history" => (0xb9a2f7, 0x6f4fe0),
        "showcase" => (0xffffff, 0xe6e6ea),
        _ => (0xffffff, 0xdddddd),
    }
}
/// The line icon that stands for a picture.
pub fn glyph(name: &str) -> &'static str {
    match name {
        "files" | "folder" => "folder",
        "home" => "house",
        "notes" => "notebook-pen",
        "terminal" => "square-terminal",
        "browser" => "globe",
        "todo" => "list-checks",
        "calculator" => "calculator",
        "settings" => "settings",
        "history" => "history",
        "showcase" => "shapes",
        "salmon" => "fish",
        "document" => "file-text",
        "picture" => "image",
        "trash" => "trash-2",
        "info" => "info",
        "warning" => "triangle-alert",
        _ => "square",
    }
}

fn gear() -> BezPath {
    let mut p = BezPath::new();
    let n = 8;
    let at = |r: f64, a: f64| (24. + r * a.cos(), 24. + r * a.sin());
    let step = std::f64::consts::TAU / n as f64;
    for i in 0..n {
        let a = i as f64 * step;
        for (k, (r, d)) in
            [(14.8, -0.30), (19.8, -0.17), (19.8, 0.17), (14.8, 0.30)].into_iter().enumerate()
        {
            let q = at(r, a + d);
            if i == 0 && k == 0 { p.move_to(q) } else { p.line_to(q) }
        }
    }
    p.close_path();
    p
}
thread_local! { static PATHS: RefCell<HashMap<&'static str, BezPath>> = RefCell::default(); }
pub fn path(d: &'static str) -> BezPath {
    PATHS.with(|m| {
        m.borrow_mut()
            .entry(d)
            .or_insert_with(|| if d == "GEAR" { gear() } else { BezPath::from_svg(d).expect(d) })
            .clone()
    })
}

/// The salmon in one colour. `back` shows through its eye.
pub fn mark(c: &mut Canvas, x: f32, y: f32, size: f32, color: Rgba, back: Rgba) {
    let k = size / 48.;
    for (d, _, _) in &layers("salmon")[..3] {
        c.path(&path(d), x, y, k, &color.into())
    }
    c.path(&path("M13.300 18.800a3 3 0 1 0 0 6a3 3 0 1 0 0-6z"), x, y, k, &back.into());
    c.stroke(&path("M21.500 16.500c2.200 5 2.200 11 0 16"), x, y, k, 2.4 * k, back);
}

/// A line icon, for toolbars.
pub fn tool(c: &mut Canvas, t: &Theme, name: &str, x: f32, y: f32, size: f32, color: Rgba) {
    let d = line(name);
    if d.is_empty() {
        return;
    }
    if t.icons == Icons::Pixel {
        return crate::pixels::small(c, name, x, y, size, color);
    }
    c.stroke(
        &path(d),
        x,
        y,
        size / 24.,
        t.stroke * size / 16. * if size < 14. { 1.1 } else { 1. },
        color,
    );
}

fn paint(c: &mut Canvas, l: &Layer, x: f32, y: f32, k: f32, col: Rgba, fill: Option<Fill>) {
    let p = path(l.0);
    if l.2 > 0. {
        c.stroke(&p, x, y, k, l.2 * k, col)
    } else {
        c.path(&p, x, y, k, &fill.unwrap_or(col.into()))
    }
}

/// A line icon as a picture, for apps that have no picture of their own.
fn plaque(c: &mut Canvas, t: &Theme, name: &str, x: f32, y: f32, size: f32) {
    if size < 28. {
        return tool(c, t, name, x, y, size, t.accent);
    }
    let ground = rect(x, y, size, size).inset((size * 0.06).round());
    let look = match t.icons {
        Icons::Line => skin(WHITE, hex(0x18181b)).round(size * 0.24).line(1., hex(0xe4e4e7)),
        Icons::Tonal => skin(t.accent, WHITE).round(size / 2.),
        Icons::Pixel => skin(hex(0xc0c0c0), hex(0x000080)).edge(0., WHITE, hex(0x808080)),
        Icons::Contrast => skin(BLACK, hex(0xffff00)).line(2., WHITE),
        Icons::Inked | Icons::Manga => skin(WHITE, t.text).round(size * 0.2).line(2.5, t.text),
        _ => skin(two(t.accent.mix(WHITE, 0.25), t.accent), WHITE).round(size * 0.22),
    };
    c.skin(ground, &look);
    let sign = (size * 0.54).round();
    let at = ground.middle(sign, sign);
    tool(c, t, name, at.x, at.y, sign, look.ink);
}

/// A picture of an app, a file or a message.
pub fn picture(c: &mut Canvas, t: &Theme, name: &str, x: f32, y: f32, size: f32) {
    if !is_picture(name) {
        return plaque(c, t, name, x, y, size);
    }
    let k = size / 48.;
    let (main, deep, spot) = hue(name);
    let (main, deep, spot) = (hex(main), hex(deep), hex(spot));
    let ls = layers(name);
    let plain = |i: Ink| match i {
        Main => main,
        Deep => deep,
        Paper => WHITE,
        Dark => hex(0x2b2f36),
        Spot => spot,
        Mark => hex(0x9aa3af),
    };
    match t.icons {
        Icons::Line => {
            if name == "salmon" {
                return mark(c, x, y, size, t.text, WHITE);
            }
            let r = rect(x, y, size, size);
            if size >= 28. {
                c.skin(
                    r,
                    &skin(WHITE, BLACK).round(size * 0.24).line(1., hex(0xe4e4e7)).shade(drop(
                        1.,
                        3.,
                        0.,
                        BLACK.a(8),
                    )),
                );
                let s = (size * 0.54).round();
                let q = r.middle(s, s);
                c.stroke(&path(line(glyph(name))), q.x, q.y, s / 24., 1.6 * s / 20., hex(0x18181b))
            } else {
                c.stroke(
                    &path(line(glyph(name))),
                    x,
                    y,
                    size / 24.,
                    t.stroke * size / 18.,
                    hex(0x3f3f46),
                )
            }
        }
        Icons::Contrast if name == "salmon" => mark(c, x, y, size, hex(0xffff00), BLACK),
        Icons::Contrast => c.stroke(
            &path(line(glyph(name))),
            x,
            y,
            size / 24.,
            t.stroke * size / 20.,
            hex(0xffff00),
        ),
        Icons::Tonal => {
            let tint = [
                ("files", 0x1976d2),
                ("notes", 0xf57c00),
                ("terminal", 0x455a64),
                ("browser", 0x0288d1),
                ("todo", 0x388e3c),
                ("calculator", 0x5d4037),
                ("settings", 0x546e7a),
                ("history", 0x00796b),
                ("showcase", 0xc2185b),
                ("salmon", 0xe64a3c),
                ("folder", 0x5f6368),
                ("home", 0x5f6368),
                ("document", 0x1976d2),
                ("picture", 0xd32f2f),
                ("info", 0x0288d1),
                ("warning", 0xed6c02),
            ]
            .iter()
            .find(|i| i.0 == name)
            .map_or(0x616161, |i| i.1);
            let r = rect(x, y, size, size);
            let ground = hex(tint);
            let see = |i: Ink| match i {
                Main | Deep if false => WHITE,
                Main => WHITE,
                Paper => ground.mix(WHITE, 0.16),
                Deep => WHITE.mix(ground, 0.32),
                Dark => WHITE,
                Spot => WHITE.mix(ground, 0.18),
                Mark => WHITE.mix(ground, 0.1),
            };
            let see = |i: Ink| match (name, i) {
                ("notes" | "document", Paper) => WHITE,
                ("notes" | "document", Main) => WHITE.mix(ground, 0.3),
                ("notes" | "document", Mark) => ground.mix(WHITE, 0.25),
                ("notes", Spot | Deep) => WHITE,
                ("notes", Dark) => WHITE,
                ("terminal", Dark) => WHITE,
                ("terminal", Main) => WHITE.mix(ground, 0.32),
                ("terminal", Paper) => ground,
                ("history", Dark | Mark | Spot) => WHITE,
                ("warning", Dark) => ground,
                _ => see(i),
            };
            if size >= 28. {
                c.skin(
                    r,
                    &skin(ground, WHITE).round(size / 2.).shade(drop(1., 3., 0., BLACK.a(25))),
                );
                let s = size * 0.60;
                let (x, y, k) = (x + (size - s) / 2., y + (size - s) / 2., s / 48.);
                for l in ls {
                    paint(c, l, x, y, k, see(l.1), None)
                }
            } else {
                let single = |i: Ink| match i {
                    Main => ground,
                    Deep => ground.mix(BLACK, 0.18),
                    Paper => WHITE,
                    Dark => {
                        if name == "warning" {
                            WHITE
                        } else if name == "terminal" || name == "todo" || name == "history" {
                            ground.mix(BLACK, 0.25)
                        } else {
                            WHITE
                        }
                    }
                    Spot => {
                        if name == "browser" {
                            WHITE.a(75)
                        } else {
                            ground.mix(WHITE, 0.35)
                        }
                    }
                    Mark => ground.mix(WHITE, 0.3),
                };
                for l in ls {
                    let col = if matches!(name, "notes" | "document") && l.1 == Paper {
                        ground.mix(WHITE, 0.82)
                    } else {
                        single(l.1)
                    };
                    paint(c, l, x, y, k, col, None)
                }
            }
        }
        Icons::Squircle => {
            if !matches!(
                name,
                "folder"
                    | "home"
                    | "document"
                    | "picture"
                    | "salmon"
                    | "trash"
                    | "info"
                    | "warning"
            ) && size >= 20.
            {
                let (a, b) = tile(name);
                let r = rect(x, y, size, size).inset(size * 0.04);
                c.skin(
                    r,
                    &skin(two(hex(a), hex(b)), BLACK)
                        .round(size * 0.22)
                        .line(if size > 30. { 0.7 } else { 0. }, BLACK.a(14))
                        .shade(drop(size * 0.03, size * 0.07, 0., BLACK.a(38)))
                        .shade(inner(1., 0., WHITE.a(55))),
                );
                let f = if matches!(name, "terminal") { 0.86 } else { 0.70 };
                let s = size * f;
                let (x, y, k) = (x + (size - s) / 2., y + (size - s) / 2., s / 48.);
                for l in ls {
                    if name == "terminal" && l.2 == 0. {
                        continue;
                    }
                    let col = match (name, l.1) {
                        ("files", Main) => hex(0xf4fbff),
                        ("files", Deep) => hex(0xb5dcff),
                        ("files", Paper) => hex(0xffffff),
                        ("calculator", Main) => CLEAR,
                        ("calculator", Paper) => hex(0xf0f1f3),
                        ("history", Main) => hex(0xffffff),
                        ("settings", Main) => hex(0x5d646e),
                        ("settings", Paper) => hex(0xc6cbd2),
                        ("settings", Deep) => hex(0x5d646e),
                        ("notes" | "todo", Paper) => hex(0xffffff),
                        (_, i) => plain(i),
                    };
                    if col.3 > 0 {
                        paint(
                            c,
                            l,
                            x,
                            y,
                            k,
                            col,
                            (l.2 == 0. && l.1 == Main)
                                .then(|| two(col.mix(WHITE, 0.18), col.mix(BLACK, 0.08))),
                        )
                    }
                }
            } else {
                let (main, deep) = if matches!(name, "folder" | "files") {
                    (hex(0x6fbdf5), hex(0x3d93d8))
                } else {
                    (main, deep)
                };
                for l in ls {
                    let col = match l.1 {
                        Main => main,
                        Deep => deep,
                        i => plain(i),
                    };
                    if l.1 == Paper && l.2 == 0. {
                        c.stroke(&path(l.0), x, y, k, (1.4 * k).max(0.6), hex(0xa9afb8))
                    }
                    paint(c, l, x, y, k, col, (l.2 == 0.).then(|| two(col.mix(WHITE, 0.15), col)))
                }
            }
        }
        Icons::Flat => {
            // paper-like shapes: a darker foot and a light crest
            let (main, deep) = if name == "files" || name == "folder" {
                (hex(0x3daee9), hex(0x2077a8))
            } else {
                (main, deep)
            };
            for l in ls {
                let col = match l.1 {
                    Main => main,
                    Deep => deep,
                    i => plain(i),
                };
                if l.2 == 0. {
                    let p = path(l.0);
                    if size >= 28. {
                        c.path(&p, x, y + 1.2 * k, k, &Fill::Solid(BLACK.a(22)));
                    }
                    if l.1 == Paper {
                        c.stroke(&p, x, y, k, (1.2 * k).max(0.7), hex(0xb0b7be))
                    }
                    paint(c, l, x, y, k, col, Some(two(col.mix(WHITE, 0.08), col.mix(BLACK, 0.06))))
                } else {
                    paint(c, l, x, y, k, col, None)
                }
            }
        }
        Icons::Soft => {
            // one thin darker line around soft colours
            let blueish = |c: Rgba| c.mix(hex(0xe8ecf0), 0.10);
            let (main, deep) = if name == "files" || name == "folder" {
                (hex(0x8fbce6), hex(0x5e93c8))
            } else {
                (blueish(main), blueish(deep))
            };
            for l in ls {
                let col = match l.1 {
                    Main => main,
                    Deep => deep,
                    i => plain(i),
                };
                if l.2 > 0. {
                    paint(c, l, x, y, k, col, None);
                    continue;
                }
                let p = path(l.0);
                if size >= 28. {
                    c.path(&p, x, y + 1.6 * k, k, &Fill::Solid(BLACK.a(16)))
                }
                let rim = if l.1 == Paper { hex(0x8d959d) } else { col.mix(BLACK, 0.38) };
                c.stroke(&p, x, y, k, (1.5 * k).max(0.9), rim);
                paint(c, l, x, y, k, col, Some(two(col.mix(WHITE, 0.30), col.mix(BLACK, 0.04))))
            }
        }
        Icons::Gloss => {
            if size >= 28. {
                for l in ls.iter().filter(|l| l.2 == 0.) {
                    let p = path(l.0);
                    for (d, a) in [(1.6, 10), (0.9, 12)] {
                        c.path(
                            &p,
                            x + d * k * 1.4,
                            y + d * k * 1.6,
                            k,
                            &Fill::Solid(hex(0x1a2a4a).a(a)),
                        )
                    }
                }
            }
            for l in ls {
                let col = plain(l.1);
                if l.2 == 0. {
                    let p = path(l.0);
                    let rim = if l.1 == Paper { hex(0x7d8ca3) } else { col.mix(BLACK, 0.45) };
                    c.stroke(&p, x, y, k, (2. * k).max(1.), rim);
                    let f = if l.1 == Paper {
                        two(WHITE, hex(0xdfe7f2))
                    } else {
                        Fill::Diagonal(vec![
                            (0., col.mix(WHITE, 0.62)),
                            (0.42, col.mix(WHITE, 0.12)),
                            (1., col.mix(BLACK, 0.18)),
                        ])
                    };
                    paint(c, l, x, y, k, col, Some(f));
                } else {
                    paint(c, l, x, y, k, if l.1 == Mark { hex(0x7d93b5) } else { col }, None)
                }
            }
        }
        Icons::Inked | Icons::Manga => {
            let inked = t.icons == Icons::Inked;
            let ink = hex(0x141414);
            let w = (if inked { 3.4 } else { 3. } * k).max(1.4);
            let solid: Vec<_> = ls.iter().filter(|l| l.2 == 0.).collect();
            if inked && size >= 28. {
                for l in &solid {
                    let p = path(l.0);
                    c.path(&p, x + 2.4 * k, y + 2.6 * k, k, &Fill::Solid(ink));
                    c.stroke(&p, x + 2.4 * k, y + 2.6 * k, k, w, ink)
                }
            }
            for l in ls {
                let p = path(l.0);
                let col = if inked {
                    match l.1 {
                        Paper => WHITE,
                        Dark => ink,
                        Mark => ink,
                        i => {
                            let c = plain(i);
                            if i == Deep { c.mix(WHITE, 0.1) } else { c }
                        }
                    }
                } else {
                    match l.1 {
                        Main => WHITE,
                        Deep => hex(0x141414),
                        Paper => WHITE,
                        Dark | Mark => ink,
                        Spot => hex(0xd9153b),
                    }
                };
                if l.2 == 0. {
                    c.stroke(&p, x, y, k, w, ink);
                    if !inked && l.1 == Main {
                        c.path(&p, x, y, k, &Fill::Solid(WHITE));
                        tone(c, &p, x, y, k, size)
                    } else {
                        c.path(&p, x, y, k, &col.into())
                    }
                } else {
                    let col = if !inked && l.1 == Paper && name != "terminal" && name != "info" {
                        ink
                    } else if !inked && l.1 == Paper {
                        if name == "terminal" { WHITE } else { ink }
                    } else {
                        col
                    };
                    c.stroke(&p, x, y, k, l.2.max(2.6) * k, col)
                }
            }
        }
        Icons::Pixel => crate::pixels::large(c, name, x, y, size),
    }
}

/// Screentone inside of a shape, heavier towards the bottom right.
fn tone(c: &mut Canvas, p: &BezPath, x: f32, y: f32, k: f32, size: f32) {
    let step = if size >= 28. { 3.4 } else { 2.6 };
    let (b, s, mut dots) = (p.bounding_box(), (step / k) as f64, BezPath::new());
    let (mut j, mut v) = (0, b.y0);
    while v < b.y1 {
        let mut u = b.x0 + if j % 2 == 0 { 0. } else { s / 2. };
        while u < b.x1 {
            let heavy = ((u - b.x0) / b.width() * 0.5 + (v - b.y0) / b.height() - 0.45) / 1.05;
            if heavy > 0.05 && p.contains((u, v).into()) {
                dots.extend(
                    vello_cpu::kurbo::Circle::new((u, v), s * (0.12 + 0.26 * heavy))
                        .path_elements(0.1),
                )
            }
            u += s;
        }
        v += s / 2.;
        j += 1;
    }
    c.path(&dots, x, y, k, &Fill::Solid(hex(0x141414)));
}

/// The layers of a picture as flat shapes, for the pixel version.
pub fn flat(name: &str) -> Vec<(BezPath, u8, f32)> {
    layers(name).iter().map(|l| (path(l.0), l.1 as u8, l.2)).collect()
}
pub fn hues(name: &str) -> (Rgba, Rgba, Rgba) {
    let h = hue(name);
    (hex(h.0), hex(h.1), hex(h.2))
}

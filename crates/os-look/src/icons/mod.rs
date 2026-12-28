//! Our own pictures for apps and files, drawn from a few layers on a 48 grid. Every theme gives the
//! same layers its own treatment: glossy, flat, inked, pixelled, on a tile, or as a line.

use std::cell::RefCell;
use std::collections::HashMap;

use vello_cpu::kurbo::{BezPath, Shape};

use crate::canvas::*;
use crate::lucide::line;
use crate::skin::*;
use crate::theme::{Icons, Theme};
use shapes::{Ink, Layer, hue, layers};

pub use logo::logo_mark;
pub use pebble::{pebble_is_too_large, small_salmon};
pub use shapes::glyph;

mod inked;
mod logo;
mod pebble;
mod shaded;
mod shapes;
mod tonal;

pub const APPS: [&str; 16] = [
    "files",
    "notes",
    "terminal",
    "browser",
    "todo",
    "calculator",
    "settings",
    "history",
    "showcase",
    "usage",
    "activity",
    "schedule",
    "apps",
    "mail",
    "chat",
    "table",
];

/// The other pictures.
const THINGS: [&str; 9] =
    ["salmos", "salmon", "folder", "home", "document", "picture", "trash", "info", "warning"];

/// True for the names that have a picture with colors, and not only lines.
pub fn is_picture(name: &str) -> bool {
    APPS.contains(&name) || THINGS.contains(&name)
}

/// A picture to draw, and the colors that it has everywhere.
pub(crate) struct Icon<'a> {
    name: &'a str,
    x: f32,
    y: f32,
    size: f32,
    /// How large one unit of the grid is.
    k: f32,
    main: Rgba,
    deep: Rgba,
    spot: Rgba,
}

impl Icon<'_> {
    fn plain(&self, ink: Ink) -> Rgba {
        match ink {
            Ink::Main => self.main,
            Ink::Deep => self.deep,
            Ink::Paper => WHITE,
            Ink::Dark => hex(0x2b2f36),
            Ink::Spot => self.spot,
            Ink::Mark => hex(0x9aa3af),
        }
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

/// The salmon of the agent in one colour. `back` shows through its eye.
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
    if t.icons == Icons::Pebble {
        return pebble::pebble(c, t, name, name, x, y, size);
    }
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
    if name == "salmos" {
        return logo::logo(c, t, x, y, size);
    }
    let (main, deep, spot) = hues(name);
    let icon = Icon { name, x, y, size, k: size / 48., main, deep, spot };
    match t.icons {
        Icons::Line if name == "salmon" => mark(c, x, y, size, t.text, WHITE),
        Icons::Line if size < 28. => sign(c, &icon, t.stroke * size / 18., hex(0x3f3f46)),
        Icons::Line => {
            let ground = rect(x, y, size, size);
            let shade = drop(1., 3., 0., BLACK.alpha(8));
            let look = skin(WHITE, BLACK).round(size * 0.24).line(1., hex(0xe4e4e7)).shade(shade);
            c.skin(ground, &look);
            let size = (size * 0.54).round();
            let at = ground.middle(size, size);
            let small = Icon { x: at.x, y: at.y, size, ..icon };
            sign(c, &small, 1.6 * size / 20., hex(0x18181b))
        }
        Icons::Contrast if name == "salmon" => mark(c, x, y, size, hex(0xffff00), BLACK),
        Icons::Contrast => sign(c, &icon, t.stroke * size / 20., hex(0xffff00)),
        Icons::Pebble if name == "salmon" => pebble::salmon_sign(c, x, y, size),
        Icons::Pebble => pebble::pebble(c, t, name, glyph(name), x, y, size),
        Icons::Tonal => tonal::tonal(c, &icon),
        Icons::Squircle => shaded::squircle(c, &icon),
        Icons::Flat => shaded::flat(c, &icon),
        Icons::Soft => shaded::soft(c, &icon),
        Icons::Gloss => shaded::gloss(c, &icon),
        Icons::Inked | Icons::Manga => inked::inked(c, t, &icon),
        Icons::Pixel => crate::pixels::large(c, name, x, y, size),
    }
}

/// The line icon of a picture.
fn sign(c: &mut Canvas, icon: &Icon, width: f32, color: Rgba) {
    c.stroke(&path(line(glyph(icon.name))), icon.x, icon.y, icon.size / 24., width, color)
}

/// The layers of a picture as flat shapes, for the pixel version.
pub fn flat(name: &str) -> Vec<(BezPath, u8, f32)> {
    layers(name).iter().map(|l| (path(l.0), l.1 as u8, l.2)).collect()
}
pub fn hues(name: &str) -> (Rgba, Rgba, Rgba) {
    let h = hue(name);
    (hex(h.0), hex(h.1), hex(h.2))
}

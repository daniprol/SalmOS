//! Icons for the time of 16 colours: the same pictures, with hard edges and a black outline, and
//! hand-set 16x16 toolbar pictures.

use crate::canvas::*;
use crate::icons::{flat, hues, path};
use crate::lucide::line;
use crate::skin::*;

/// Main, deep and spot colours out of the old palette.
fn colours(name: &str) -> (Rgba, Rgba, Rgba) {
    let (m, d, s) = match name {
        "files" | "folder" => (0xffe066, 0xc0a000, 0xffffff),
        "notes" => (0x0000c0, 0xff0000, 0xffff00),
        "terminal" => (0x000080, 0, 0xffffff),
        "browser" => (0x0060d0, 0x000080, 0x00a040),
        "todo" => (0xc08040, 0x804000, 0x008000),
        "calculator" => (0xa0a0a4, 0x808080, 0xff0000),
        "settings" => (0xa0a0a4, 0x606060, 0),
        "history" => (0x008080, 0x004040, 0xff0000),
        "showcase" => (0xff0000, 0x00a000, 0x0000ff),
        "mail" => (0x00a0e0, 0x000080, 0xff0000),
        "chat" => (0x8000c0, 0x400080, 0xffff00),
        "salmon" => (0xff8060, 0xc04020, 0),
        "document" => (0xc0c0c0, 0x808080, 0),
        "picture" => (0x80d0ff, 0x008000, 0xffff00),
        "trash" => (0xa0a0a4, 0x808080, 0),
        "info" => (0x0000ff, 0, 0),
        "warning" => (0xffff00, 0, 0),
        _ => {
            let h = hues(name);
            return h;
        }
    };
    (hex(m), hex(d), hex(s))
}

pub fn large(c: &mut Canvas, name: &str, x: f32, y: f32, size: f32) {
    let k = size / 48.;
    let (x, y) = (x.round(), y.round());
    let (m, d, s) = colours(name);
    let ls = flat(name);
    c.sharp(true);
    for (p, _, w) in &ls {
        if *w == 0. {
            c.stroke(p, x, y, k, 2., BLACK)
        }
    }
    for (p, ink, w) in &ls {
        let col = match ink {
            0 => m,
            1 => d,
            2 => WHITE,
            3 => BLACK,
            4 => s,
            _ => hex(0x808080),
        };
        if *w == 0. {
            if *ink != 3 {
                c.stroke(p, x, y, k, 2., BLACK)
            }
            c.path(p, x, y, k, &col.into());
            if *ink < 2 && size > 20. {
                // light from the top left
                c.path(p, x + 1., y + 1., k, &col.mix(WHITE, 0.65).into());
                c.path(p, x + 2., y + 2., k, &col.into());
            }
        } else {
            c.stroke(
                p,
                x,
                y,
                k,
                (*w * k).max(1.).round(),
                if *ink == 2 && name == "terminal" { WHITE } else { col },
            )
        }
    }
    c.sharp(false);
}

pub fn small(c: &mut Canvas, name: &str, x: f32, y: f32, size: f32, color: Rgba) {
    c.sharp(true);
    c.stroke(&path(line(name)), x.round() + 0.5, y.round() + 0.5, (size - 1.) / 24., 1.15, color);
    c.sharp(false);
}

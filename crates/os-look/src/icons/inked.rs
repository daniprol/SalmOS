//! The same layers with ink: pop, and manga with its screentone.

use super::shapes::Ink::*;
use super::*;

/// Thick black lines around plain colors, or around white paper.
pub fn inked(c: &mut Canvas, t: &Theme, icon: &Icon) {
    let Icon { name, x, y, size, k, .. } = *icon;
    let ls = layers(name);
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
                    let c = icon.plain(i);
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

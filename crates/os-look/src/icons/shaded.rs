//! The same layers with thin lines, soft colors or gloss.

use super::shapes::Ink::*;
use super::shapes::*;
use super::*;

/// macOS: on a rounded tile with a shadow.
pub fn squircle(c: &mut Canvas, icon: &Icon) {
    let Icon { name, x, y, size, k, main, deep, .. } = *icon;
    let ls = layers(name);
    if !matches!(
        name,
        "folder" | "home" | "document" | "picture" | "salmon" | "trash" | "info" | "warning"
    ) && size >= 20.
    {
        let (a, b) = tile(name);
        let r = rect(x, y, size, size).inset(size * 0.04);
        c.skin(
            r,
            &skin(two(hex(a), hex(b)), BLACK)
                .round(size * 0.22)
                .line(if size > 30. { 0.7 } else { 0. }, BLACK.alpha(14))
                .shade(drop(size * 0.03, size * 0.07, 0., BLACK.alpha(38)))
                .shade(inner(1., 0., WHITE.alpha(55))),
        );
        let f = if matches!(name, "terminal" | "activity") { 0.86 } else { 0.70 };
        let s = size * f;
        let (x, y, k) = (x + (size - s) / 2., y + (size - s) / 2., s / 48.);
        for l in ls {
            if matches!(name, "terminal" | "activity") && l.2 == 0. {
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
                (_, i) => icon.plain(i),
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
                i => icon.plain(i),
            };
            if l.1 == Paper && l.2 == 0. {
                c.stroke(&path(l.0), x, y, k, (1.4 * k).max(0.6), hex(0xa9afb8))
            }
            paint(c, l, x, y, k, col, (l.2 == 0.).then(|| two(col.mix(WHITE, 0.15), col)))
        }
    }
}

/// KDE: paper-like shapes, with a darker foot and a light crest.
pub fn flat(c: &mut Canvas, icon: &Icon) {
    let Icon { name, x, y, size, k, main, deep, .. } = *icon;
    let ls = layers(name);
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
            i => icon.plain(i),
        };
        if l.2 == 0. {
            let p = path(l.0);
            if size >= 28. {
                c.path(&p, x, y + 1.2 * k, k, &Fill::Solid(BLACK.alpha(22)));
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

/// Xfce: one thin darker line around soft colors.
pub fn soft(c: &mut Canvas, icon: &Icon) {
    let Icon { name, x, y, size, k, main, deep, .. } = *icon;
    let ls = layers(name);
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
            i => icon.plain(i),
        };
        if l.2 > 0. {
            paint(c, l, x, y, k, col, None);
            continue;
        }
        let p = path(l.0);
        if size >= 28. {
            c.path(&p, x, y + 1.6 * k, k, &Fill::Solid(BLACK.alpha(16)))
        }
        let rim = if l.1 == Paper { hex(0x8d959d) } else { col.mix(BLACK, 0.38) };
        c.stroke(&p, x, y, k, (1.5 * k).max(0.9), rim);
        paint(c, l, x, y, k, col, Some(two(col.mix(WHITE, 0.30), col.mix(BLACK, 0.04))))
    }
}

/// Windows XP: a dark rim, and light from the top left.
pub fn gloss(c: &mut Canvas, icon: &Icon) {
    let Icon { name, x, y, size, k, .. } = *icon;
    let ls = layers(name);
    if size >= 28. {
        for l in ls.iter().filter(|l| l.2 == 0.) {
            let p = path(l.0);
            for (d, a) in [(1.6, 10), (0.9, 12)] {
                c.path(
                    &p,
                    x + d * k * 1.4,
                    y + d * k * 1.6,
                    k,
                    &Fill::Solid(hex(0x1a2a4a).alpha(a)),
                )
            }
        }
    }
    for l in ls {
        let col = icon.plain(l.1);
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

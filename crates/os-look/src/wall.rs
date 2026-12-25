//! Wallpapers, drawn by the program. One for each theme.

use vello_cpu::kurbo::{BezPath, Circle, Shape};

use crate::canvas::*;
use crate::skin::*;
use crate::theme::Wall;

/// The same "random" number for the same place, so that a wallpaper never changes.
fn noise(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2_ae35);
    x ^= x >> 16;
    (x % 10_000) as f32 / 10_000.
}
fn shape(points: &[(f32, f32)]) -> BezPath {
    let mut p = BezPath::new();
    for (i, q) in points.iter().enumerate() {
        let q = (q.0 as f64, q.1 as f64);
        if i == 0 { p.move_to(q) } else { p.line_to(q) }
    }
    p.close_path();
    p
}
fn svg(d: &str) -> BezPath {
    BezPath::from_svg(d).expect("a path")
}

pub fn wall(c: &mut Canvas, kind: Wall) {
    let (w, h) = (c.w, c.h);
    let all = rect(0., 0., w, h);
    match kind {
        Wall::Plain => c.rect(all, hex(0x008080)),
        Wall::Black => c.rect(all, BLACK),
        Wall::Meadow => meadow(c, w, h),
        Wall::Ridges => ridges(c, w, h),
        Wall::Facets => facets(c, w, h),
        Wall::Sheets => sheets(c, w, h),
        Wall::Grid => {
            c.rect(all, hex(0xf7f7f8));
            let step = 40.;
            let (mut x, mut y) = (w / 2. % step, h / 2. % step);
            while x < w {
                c.rect(rect(x, 0., 1., h), hex(0xe9e9ec));
                x += step
            }
            while y < h {
                c.rect(rect(0., y, w, 1.), hex(0xe9e9ec));
                y += step
            }
            c.glow(w * 0.5, h * 0.42, w * 0.62, hex(0xf7f7f8), hex(0xf7f7f8).a(0));
            c.glow(w * 0.78, h * 0.12, w * 0.42, hex(0xc7d2fe).a(48), hex(0xc7d2fe).a(0));
            c.glow(w * 0.2, h * 0.92, w * 0.40, hex(0xfbcfe8).a(42), hex(0xfbcfe8).a(0));
        }
        Wall::Dots => pop(c, w, h),
        Wall::Speed => speed(c, w, h),
        Wall::Waves => waves(c, w, h),
    }
}

fn meadow(c: &mut Canvas, w: f32, h: f32) {
    c.skin(
        rect(0., 0., w, h),
        &skin(
            down(&[
                (0., hex(0x2b6fd0)),
                (0.34, hex(0x5f9fe8)),
                (0.62, hex(0xb7dbf8)),
                (1., hex(0xd8ecfb)),
            ]),
            BLACK,
        ),
    );
    // Clouds: round puffs, a flat foot, and a little shade below.
    let puff = |c: &mut Canvas, x: f32, y: f32, r: f32, col: Rgba| {
        c.skin(
            rect(x - r, y - r, r * 2., r * 2.),
            &skin(Fill::None, BLACK).round(r).shade(drop(0., r * 0.9, 0., col)),
        )
    };
    let cloud = |c: &mut Canvas, seed: u32, x: f32, y: f32, s: f32| {
        for pass in 0..2 {
            for i in 0..13u32 {
                let u = (i as f32 / 12.) * 2. - 1.;
                let bulge = (1. - u * u).max(0.05).sqrt();
                let r = (9. + 24. * bulge * (0.55 + 0.45 * noise(seed * 50 + i))) * s;
                puff(
                    c,
                    x + u * 105. * s,
                    y - r * 0.55 + (1 - pass) as f32 * 7. * s,
                    r,
                    if pass == 0 { hex(0x9fc4ee).a(38) } else { WHITE.a(74) },
                )
            }
        }
    };
    for (i, (x, y, s)) in [
        (0.20, 0.16, 1.15),
        (0.43, 0.09, 0.75),
        (0.66, 0.22, 1.4),
        (0.91, 0.12, 0.95),
        (0.33, 0.38, 0.6),
        (0.86, 0.42, 0.55),
        (0.07, 0.36, 0.5),
    ]
    .into_iter()
    .enumerate()
    {
        cloud(c, i as u32 + 3, w * x, h * y, s * w / 1280.)
    }
    let hill = |c: &mut Canvas, d: &str, a: u32, b: u32| {
        let mut p = svg(d);
        p.apply_affine(vello_cpu::kurbo::Affine::scale_non_uniform(
            (w / 100.) as f64,
            (h / 100.) as f64,
        ));
        c.path(&p, 0., 0., 1., &two(hex(a), hex(b)))
    };
    hill(c, "M0 66C14 59 26 60 40 64C58 69 74 58 100 55V100H0z", 0x7fbf5a, 0x4f9a35);
    hill(c, "M0 72C10 70 20 66 34 68C56 71 70 82 100 70V100H0z", 0x9bd25c, 0x3f8f2a);
    hill(c, "M0 80C22 70 46 72 62 82C76 90 90 92 100 90V100H0z", 0x86c747, 0x2f7d1f);
    for i in 0..260u32 {
        let (x, y) = (noise(i) * w, h * (0.80 + 0.2 * noise(i + 999)));
        let g = 3. + 5. * noise(i + 77);
        c.path(
            &svg("M0 0C.2 -.5 .5 -.8 1 -1C.7 -.6 .5 -.3 .4 0z"),
            x,
            y,
            g,
            &Fill::Solid(if i % 3 == 0 { hex(0xb5e36e).a(60) } else { hex(0x2a6f1c).a(35) }),
        );
    }
    c.glow(w * 0.72, h * 0.06, w * 0.5, WHITE.a(26), WHITE.a(0));
}

fn ridge(seed: u32, base: f32, tall: f32, w: f32, h: f32, rough: f32) -> BezPath {
    let n = 128usize;
    let mut v = vec![0f32; n + 1];
    v[0] = noise(seed);
    v[n] = noise(seed + 1);
    let mut step = n;
    let mut amp = 0.9;
    let mut k = seed * 31 + 2;
    while step > 1 {
        let half = step / 2;
        let mut i = half;
        while i < n {
            v[i] = (v[i - half] + v[i + half]) / 2. + (noise(k) - 0.5) * amp;
            k += 1;
            i += step
        }
        amp *= rough;
        step = half
    }
    let mut pts = vec![(0., h)];
    for (i, y) in v.iter().enumerate() {
        pts.push((i as f32 / n as f32 * w, base - y * tall))
    }
    pts.push((w, h));
    shape(&pts)
}
fn ridges(c: &mut Canvas, w: f32, h: f32) {
    c.skin(
        rect(0., 0., w, h),
        &skin(
            down(&[
                (0., hex(0x24386e)),
                (0.28, hex(0x5a5fa3)),
                (0.50, hex(0xc487a6)),
                (0.66, hex(0xf6b38f)),
                (1., hex(0xfbd9a8)),
            ]),
            BLACK,
        ),
    );
    for i in 0..90u32 {
        let y = noise(i + 400) * h * 0.32;
        let r = 0.4 + 0.7 * noise(i + 800);
        c.path(
            &Circle::new((0., 0.), 1.).to_path(0.05),
            noise(i) * w,
            y,
            r,
            &Fill::Solid(WHITE.a((60. * (1. - y / (h * 0.32))) as u32 + 8)),
        );
    }
    c.glow(w * 0.66, h * 0.60, w * 0.36, hex(0xffe9c0).a(85), hex(0xffc58f).a(0));
    for (i, (base, tall, a, b, r)) in [
        (0.70, 0.34, 0xc58ba6, 0xe8ae9f, 0.56),
        (0.78, 0.30, 0x8f6f9c, 0xc4909d, 0.55),
        (0.88, 0.32, 0x5c5688, 0x8f6f98, 0.53),
        (0.98, 0.30, 0x37406f, 0x5a5487, 0.52),
        (1.08, 0.28, 0x1b2448, 0x2c3560, 0.52),
    ]
    .into_iter()
    .enumerate()
    {
        c.path(
            &ridge(i as u32 * 17 + 5, h * base, h * tall, w, h, r),
            0.,
            0.,
            1.,
            &two(hex(a), hex(b)),
        );
    }
}

fn facets(c: &mut Canvas, w: f32, h: f32) {
    c.rect(rect(0., 0., w, h), hex(0x1b4f8a));
    let (nx, ny) = (10u32, 6u32);
    let at = |i: u32, j: u32| {
        let (sx, sy) = (w / (nx - 1) as f32, h / (ny - 1) as f32);
        let k = j * 40 + i;
        (
            (i as f32 - 0.5) * sx + (noise(k) - 0.5) * sx * 0.75,
            (j as f32 - 0.5) * sy + (noise(k + 500) - 0.5) * sy * 0.75,
        )
    };
    let tint = |x: f32, y: f32, k: u32| {
        let t = (x / w * 0.65 + y / h * 0.35).clamp(0., 1.);
        let a = hex(0x1d99d6).mix(hex(0x5e4bb6), (t * 1.6).min(1.));
        let a = a.mix(hex(0xd4609a), ((t - 0.55) * 2.1).clamp(0., 1.));
        a.mix(if noise(k) > 0.5 { WHITE } else { hex(0x101b3c) }, 0.04 + 0.17 * noise(k + 9))
    };
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, d, e) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
            for (k, t) in [[a, b, d], [b, e, d]].into_iter().enumerate() {
                let (x, y) = ((t[0].0 + t[1].0 + t[2].0) / 3., (t[0].1 + t[1].1 + t[2].1) / 3.);
                let col = tint(x, y, j * 97 + i * 7 + k as u32);
                let p = shape(&t);
                c.path(&p, 0., 0., 1., &Fill::Solid(col));
                c.stroke(&p, 0., 0., 1., 0.7, col);
            }
        }
    }
}

fn sheets(c: &mut Canvas, w: f32, h: f32) {
    c.rect(rect(0., 0., w, h), hex(0x26418f));
    let sheet = |c: &mut Canvas, pts: [(f32, f32); 4], col: u32| {
        let q: Vec<_> = pts.iter().map(|p| (p.0 * w, p.1 * h)).collect();
        let p = shape(&q);
        for i in (1..=9).rev() {
            c.stroke(&p, 1., 3., 1., i as f32 * 3.2, BLACK.a(5));
        }
        c.path(&p, 0., 0., 1., &Fill::Solid(hex(col)))
    };
    sheet(c, [(-0.1, 0.55), (0.62, -0.2), (1.2, 0.35), (0.40, 1.3)], 0x3151b0);
    sheet(c, [(0.52, -0.2), (1.2, -0.2), (1.2, 0.75), (0.80, 0.52)], 0x00acc1);
    sheet(c, [(0.74, -0.2), (1.2, -0.2), (1.2, 0.30), (0.98, 0.33)], 0xffb300);
    sheet(c, [(-0.2, 0.62), (0.30, 0.80), (0.52, 1.2), (-0.2, 1.2)], 0xec407a);
    sheet(c, [(-0.2, 0.86), (0.16, 0.92), (0.30, 1.2), (-0.2, 1.2)], 0xf57c00);
}

fn pop(c: &mut Canvas, w: f32, h: f32) {
    let ink = hex(0x141414);
    c.rect(rect(0., 0., w, h), hex(0xffd43b));
    let k = w / 1280.;
    let halftone = |c: &mut Canvas, cx: f32, cy: f32, r: f32, col: Rgba| {
        let step = 15. * k;
        let mut p = BezPath::new();
        let n = (r / step) as i32 + 1;
        for j in -n * 2..=n * 2 {
            for i in -n..=n {
                let (x, y) =
                    ((i as f32 + if j % 2 == 0 { 0. } else { 0.5 }) * step, j as f32 * step / 2.);
                let d = (x * x + y * y).sqrt() / r;
                if d < 1. {
                    p.extend(
                        Circle::new(
                            ((cx + x) as f64, (cy + y) as f64),
                            (step * 0.44 * (1. - d).powf(0.7)) as f64,
                        )
                        .path_elements(0.1),
                    )
                }
            }
        }
        c.path(&p, 0., 0., 1., &Fill::Solid(col))
    };
    halftone(c, w * 0.10, h * 1.0, 420. * k, hex(0xff9f1c));
    halftone(c, w * 0.98, h * 0.05, 440. * k, hex(0xff7ab6));
    let inked = |c: &mut Canvas, p: &BezPath, x: f32, y: f32, s: f32, col: u32| {
        c.path(p, x + 7. * k, y + 7. * k, s, &Fill::Solid(ink));
        c.stroke(p, x + 7. * k, y + 7. * k, s, 3. * k, ink);
        c.path(p, x, y, s, &Fill::Solid(hex(col)));
        c.stroke(p, x, y, s, 3. * k, ink)
    };
    let star = {
        let mut v = vec![];
        for i in 0..32 {
            let a = i as f32 / 32. * std::f32::consts::TAU;
            let r = if i % 2 == 0 { 0.82 + 0.18 * noise(i) } else { 0.60 };
            v.push((a.cos() * r, a.sin() * r))
        }
        shape(&v)
    };
    inked(c, &star, w * 0.90, h * 0.80, 150. * k, 0xffffff);
    inked(c, &star, w * 0.90, h * 0.80, 104. * k, 0xff5d8f);
    inked(c, &Circle::new((0., 0.), 1.).to_path(0.01), w * 0.56, h * 0.06, 74. * k, 0x5ce1e6);
    inked(
        c,
        &svg(
            "M0 0C.25 -.5 .5 -.5 .75 0C1 .5 1.25 .5 1.500 0C1.750 -.5 2 -.5 2.250 0L2.250 .34C2 -.16 1.750 -.16 1.500 .34C1.250 .84 1 .84 .75 .34C.5 -.16 .25 -.16 0 .34z",
        ),
        w * 0.36,
        h * 0.88,
        96. * k,
        0xb8f34a,
    );
    inked(c, &svg("M0 0L1 .28L.42 1z"), w * 0.13, h * 0.10, 84. * k, 0xb9a5ff);
}

fn speed(c: &mut Canvas, w: f32, h: f32) {
    c.rect(rect(0., 0., w, h), WHITE);
    let (cx, cy) = (w * 0.56, h * 0.46);
    let ink = hex(0x111111);
    let far = (w * w + h * h).sqrt();
    let mut p = BezPath::new();
    let mut a = 0f32;
    let mut i = 0;
    while a < std::f32::consts::TAU {
        let (r, v) = (noise(i), noise(i + 3000));
        let wide = 0.0012 + 0.0062 * r * r;
        let start = w * (0.34 + 0.20 * v);
        let (x0, y0) = (cx + a.cos() * start, cy + a.sin() * start * 0.72);
        let q = |b: f32| (cx + b.cos() * far, cy + b.sin() * far * 0.72);
        let (l, m) = (q(a - wide), q(a + wide));
        p.move_to((x0 as f64, y0 as f64));
        p.line_to((l.0 as f64, l.1 as f64));
        p.line_to((m.0 as f64, m.1 as f64));
        p.close_path();
        a += 0.009 + 0.024 * noise(i + 6000);
        i += 1
    }
    c.path(&p, 0., 0., 1., &Fill::Solid(ink));
    let step = 6.;
    let mut d = BezPath::new();
    let n = (h / step * 2.) as i32;
    for j in 0..n {
        for i in 0..(w * 0.6 / step) as i32 {
            let (x, y) = (
                w - (i as f32 + if j % 2 == 0 { 0. } else { 0.5 }) * step,
                h - j as f32 * step / 2.,
            );
            let t = 1. - ((w - x) / (w * 0.42) + (h - y) / (h * 0.62));
            if t > 0.02 {
                d.extend(
                    Circle::new((x as f64, y as f64), (step * 0.40 * t.min(1.)) as f64)
                        .path_elements(0.1),
                )
            }
        }
    }
    c.path(&d, 0., 0., 1., &Fill::Solid(ink));
}

fn waves(c: &mut Canvas, w: f32, h: f32) {
    c.skin(
        rect(0., 0., w, h),
        &skin(
            Fill::Diagonal(vec![(0., hex(0x3f86c4)), (0.55, hex(0x2563a0)), (1., hex(0x12386a))]),
            BLACK,
        ),
    );
    c.glow(w * 0.24, h * 0.10, w * 0.55, hex(0x9fd0f5).a(55), hex(0x9fd0f5).a(0));
    for (d, a, z) in [
        ("M0 58C18 40 38 38 58 54C74 66 88 62 100 46V100H0z", 14, 3),
        ("M0 70C16 78 34 62 52 64C70 66 84 84 100 72V100H0z", 16, 4),
        ("M0 88C22 72 40 82 60 84C78 86 90 74 100 82V100H0z", 20, 6),
    ] {
        let mut p = svg(d);
        p.apply_affine(vello_cpu::kurbo::Affine::scale_non_uniform(
            (w / 100.) as f64,
            (h / 100.) as f64,
        ));
        c.path(&p, 0., 0., 1., &two(hex(0xbfe2ff).a(a * 2), hex(0xbfe2ff).a(z)));
    }
}

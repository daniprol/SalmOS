//! The wallpapers of the two comic themes.

use super::*;

/// Dots and rays, as in pop art.
pub fn pop(c: &mut Canvas, w: f32, h: f32) {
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

/// Speed lines and screentone, as in manga.
pub fn speed(c: &mut Canvas, w: f32, h: f32) {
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

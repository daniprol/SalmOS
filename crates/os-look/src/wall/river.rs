//! A clear river in the morning: lines of water that go around stones, and salmon that swim up.

use std::f32::consts::{PI, TAU};

use vello_cpu::kurbo::{Affine, BezPath, Circle, Shape};

use super::fish::{Pose, salmon, smooth, spot};
use super::{noise, shape};
use crate::canvas::*;
use crate::skin::*;

type Point = (f32, f32);

/// The picture is made for a screen of this size, and larger ones show it larger.
const SIZE: (f32, f32) = (1440., 900.);
/// The river comes from the upper right.
const TURN: f32 = -24.;
/// The stones in the water, as `(x, y, radius)` before the river is turned.
const STONES: [(f32, f32, f32); 10] = [
    (330., 250., 92.),
    (760., 520., 120.),
    (1240., 170., 86.),
    (1010., 860., 96.),
    (150., 700., 110.),
    (1500., 620., 130.),
    (620., 60., 70.),
    (1690., 260., 80.),
    (-80., 326., 80.),
    (480., 960., 90.),
];
/// The fish that are deep in the water, from the snout to the tail, and how well they are seen.
const DEEP: [([Point; 4], u32); 4] = [
    ([(1330., 610.), (1290., 660.), (1225., 700.), (1150., 760.)], 50),
    ([(1180., 742.), (1130., 775.), (1070., 800.), (1010., 850.)], 40),
    ([(1130., 40.), (1090., 52.), (1040., 60.), (985., 84.)], 45),
    ([(1428., 742.), (1395., 775.), (1350., 795.), (1300., 840.)], 40),
];
const LEAP: [Point; 4] = [(1412., 176.), (1330., 240.), (1254., 384.), (1128., 520.)];

/// Where the picture is on this screen, and how large.
struct View {
    x: f32,
    y: f32,
    k: f32,
}

pub fn river(c: &mut Canvas, w: f32, h: f32) {
    let k = (w / SIZE.0).max(h / SIZE.1);
    let view = View { x: (w - SIZE.0 * k) / 2., y: (h - SIZE.1 * k) / 2., k };
    let (cold, warm) = (hex(0xb4ded8), hex(0xfde2d6));
    c.rect(rect(0., 0., w, h), hex(0xdcefe9));
    c.glow(w, 0., w.max(h) * 0.8, cold, cold.alpha(0));
    c.glow(0., h, w.max(h) * 0.62, warm, warm.alpha(0));

    let turn = Affine::rotate_about(
        f64::from(TURN).to_radians(),
        (f64::from(SIZE.0) / 2., f64::from(SIZE.1) / 2.),
    );
    for index in 0..94u32 {
        let line = turn * open(&water(-260. + index as f32 * 17.));
        let (width, color) =
            if index % 5 == 2 { (1.2, hex(0x6fb5ae).alpha(42)) } else { (1.8, WHITE.alpha(85)) };
        c.stroke(&line, view.x, view.y, k, width * k, color);
    }
    for (index, (x, y, radius)) in STONES.into_iter().enumerate() {
        let one = turn * (Affine::translate((x.into(), y.into())) * stone(index as u32, radius));
        c.path(&one, view.x + 8. * k, view.y + 10. * k, k, &hex(0x5f9791).alpha(25).into());
        let light = Fill::Diagonal(vec![(0., hex(0xfdfefd)), (1., hex(0xc3d4d0))]);
        c.path(&one, view.x, view.y, k, &light);
    }
    for (spine, seen) in DEEP {
        let fish = salmon(&Pose::new(&spine, 1.));
        let color = hex(0xc8e6e1).mix(hex(0x8cc4bd), seen as f32 / 100.);
        for part in fish.fins.iter().chain([&fish.body]) {
            c.path(part, view.x, view.y, k, &color.into());
        }
    }
    leaping(c, &view);
}

/// The one salmon at the top of the water.
fn leaping(c: &mut Canvas, view: &View) {
    let pose = Pose::new(&LEAP, 1.);
    let fish = salmon(&pose);
    let mut fill = |path: &BezPath, fill: Fill| c.path(path, view.x, view.y, view.k, &fill);
    let fin = hex(0xd9573c);
    fish.fins.iter().for_each(|path| fill(path, fin.into()));
    fill(&fish.body, Fill::Diagonal(vec![(0., hex(0xff9176)), (1., hex(0xf4694a))]));
    fill(&fish.back, hex(0xc9472e).alpha(55).into());
    fill(&fish.belly, hex(0xffe9e0).into());
    let mut dot = |at: Point, radius: f32, color: Rgba| {
        let at = (f64::from(at.0), f64::from(at.1));
        fill(&Circle::new(at, f64::from(radius)).to_path(0.05), color.into());
    };
    let long = pose.length();
    for index in 0..46u32 {
        let at = spot(noise(index + 60), noise(index + 260));
        let radius = long * (0.0025 + noise(index + 460) * 0.004);
        dot(pose.place(at), radius, hex(0x8c2a18).alpha(80));
    }
    dot(fish.eye, long * 0.0156, hex(0xfff4ee));
    dot(fish.eye, long * 0.01, hex(0x2a1310));
    fill(&fish.side_fin, fin.into());
    let gill = open(&fish.gill);
    c.stroke(&gill, view.x, view.y, view.k, long * 0.005 * view.k, hex(0xa83a24));
}

/// One line of the water, near the height `level`. A line that would end at the front of a stone, and
/// go on beside it with a sharp corner, moves a little to one side.
fn water(level: f32) -> Vec<Point> {
    let steepest = |line: &[Point]| {
        line.windows(2).map(|two| (two[1].1 - two[0].1).abs()).fold(0f32, f32::max)
    };
    let mut line = flow_line(level);
    for aside in [3., -3., 6., -6., 8., -8.] {
        if steepest(&line) < 16. {
            break;
        }
        let other = flow_line(level + aside);
        if steepest(&other) < steepest(&line) {
            line = other;
        }
    }
    line
}

/// Far from the stones the line is straight, at the height `level`.
fn flow_line(level: f32) -> Vec<Point> {
    // What stays the same along a line: the height, less what the stones push away.
    let flow = |x: f32, y: f32| {
        STONES.iter().fold(y, |sum, (cx, cy, radius)| {
            let away = (x - cx).powi(2) + (y - cy).powi(2);
            sum - radius * radius * 1.12 * (y - cy) / away.max(1.)
        })
    };
    let mut line: Vec<Point> = Vec::new();
    for step in 0..137u8 {
        let x = f32::from(step) * 15. - 240.;
        let (middle, reach) = line.last().map_or((level, 260.), |(_, y)| (*y, 46.));
        let (mut low, mut high) = (middle - reach, middle + reach);
        for _ in 0..12 {
            let half = (low + high) / 2.;
            if flow(x, half) < level { low = half } else { high = half }
        }
        line.push((x, (low + high) / 2.));
    }
    line
}

fn open(points: &[Point]) -> BezPath {
    let mut path = BezPath::new();
    for (index, point) in points.iter().enumerate() {
        let point = (f64::from(point.0), f64::from(point.1));
        if index == 0 { path.move_to(point) } else { path.line_to(point) }
    }
    path
}

/// A stone as rivers make them, around the point 0, 0. Each number gives another one.
pub(crate) fn stone(number: u32, radius: f32) -> BezPath {
    const ROUND: f32 = 2.5;
    let (a, b) = (noise(number * 3 + 21) * 6., noise(number * 3 + 22) * 6.);
    let wide = 1. + (noise(number * 3 + 23) - 0.5) * 0.1;
    let edge: Vec<Point> = (0..20)
        .map(|index| {
            let angle = index as f32 * TAU / 20. + PI;
            let (sin, cos) = angle.sin_cos();
            let corner = (cos.abs().powf(ROUND) + sin.abs().powf(ROUND)).powf(-1. / ROUND);
            let uneven = 1. + 0.03 * (2. * angle + a).sin() + 0.024 * (3. * angle + b).sin();
            let far = radius * corner * uneven;
            (cos * far * wide, sin * far / wide)
        })
        .collect();
    shape(&smooth(&edge, true, 4))
}

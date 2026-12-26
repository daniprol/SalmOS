//! The salmon of SalmOS. It is drawn along a line, so it can swim in any pose.

use vello_cpu::kurbo::BezPath;

use super::shape;

type Point = (f32, f32);

/// The edge of the body, as `(along, across)`: 0 is the snout and 1 the root of the tail, and across
/// is measured in lengths of the body, up to the back.
const BACK: [Point; 12] = [
    (0., 0.003),
    (0.012, 0.016),
    (0.05, 0.036),
    (0.1, 0.056),
    (0.2, 0.087),
    (0.35, 0.112),
    (0.5, 0.108),
    (0.65, 0.085),
    (0.8, 0.055),
    (0.9, 0.041),
    (0.96, 0.044),
    (1., 0.054),
];
const BELLY: [Point; 11] = [
    (1., -0.052),
    (0.96, -0.043),
    (0.9, -0.04),
    (0.8, -0.05),
    (0.68, -0.076),
    (0.52, -0.106),
    (0.38, -0.114),
    (0.2, -0.082),
    (0.1, -0.05),
    (0.04, -0.026),
    (0.01, -0.012),
];
const TAIL: [Point; 11] = [
    (1.05, 0.085),
    (1.11, 0.122),
    (1.17, 0.148),
    (1.165, 0.11),
    (1.14, 0.055),
    (1.125, 0.),
    (1.14, -0.055),
    (1.16, -0.112),
    (1.16, -0.146),
    (1.1, -0.118),
    (1.05, -0.083),
];
const FINS: [&[Point]; 4] = [
    &[
        (0.41, 0.108),
        (0.435, 0.15),
        (0.465, 0.186),
        (0.485, 0.188),
        (0.505, 0.155),
        (0.545, 0.122),
        (0.575, 0.095),
        (0.5, 0.1),
    ],
    &[(0.755, 0.06), (0.775, 0.078), (0.8, 0.093), (0.815, 0.091), (0.808, 0.07), (0.81, 0.05)],
    &[
        (0.535, -0.098),
        (0.565, -0.14),
        (0.605, -0.166),
        (0.622, -0.16),
        (0.612, -0.12),
        (0.6, -0.086),
    ],
    &[
        (0.735, -0.06),
        (0.752, -0.105),
        (0.785, -0.136),
        (0.802, -0.132),
        (0.81, -0.09),
        (0.838, -0.044),
    ],
];
const SIDE_FIN: [Point; 7] = [
    (0.205, -0.04),
    (0.25, -0.062),
    (0.31, -0.092),
    (0.35, -0.098),
    (0.345, -0.078),
    (0.3, -0.05),
    (0.235, -0.026),
];
const GILL: [Point; 5] =
    [(0.182, 0.078), (0.208, 0.045), (0.217, 0.), (0.208, -0.045), (0.18, -0.074)];
const EYE: Point = (0.075, 0.02);

/// Points between these, on a smooth line through all of them.
pub(crate) fn smooth(points: &[Point], is_closed: bool, steps: usize) -> Vec<Point> {
    let count = points.len() as isize;
    let at = |i: isize| {
        let i = if is_closed { i.rem_euclid(count) } else { i.clamp(0, count - 1) };
        points[i as usize]
    };
    let between = |i: isize, u: f32| {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        let one = |a: f32, b: f32, c: f32, d: f32| {
            let square = (2. * a - 5. * b + 4. * c - d) * u * u;
            0.5 * (2. * b + (c - a) * u + square + (3. * b - a - 3. * c + d) * u * u * u)
        };
        (one(a.0, b.0, c.0, d.0), one(a.1, b.1, c.1, d.1))
    };
    let parts = if is_closed { count } else { count - 1 };
    let mut line: Vec<Point> = (0..parts)
        .flat_map(|i| (0..steps).map(move |step| (i, step as f32 / steps as f32)))
        .map(|(i, u)| between(i, u))
        .collect();
    if !is_closed {
        line.push(at(count - 1));
    }
    line
}

/// A line from the snout to the tail, on which a fish lies.
pub(crate) struct Pose {
    spine: Vec<Point>,
    /// How far each point of the spine is from the snout.
    far: Vec<f32>,
    /// More than 1 for a round fish.
    fat: f32,
}

impl Pose {
    pub(crate) fn new(spine: &[Point], fat: f32) -> Pose {
        let spine = smooth(spine, false, 24);
        let mut far = vec![0.];
        for two in spine.windows(2) {
            let step = (two[1].0 - two[0].0).hypot(two[1].1 - two[0].1);
            far.push(far[far.len() - 1] + step);
        }
        Pose { spine, far, fat }
    }

    pub(crate) fn length(&self) -> f32 {
        self.far[self.far.len() - 1]
    }

    /// Where a point of the fish is.
    pub(crate) fn place(&self, (along, across): Point) -> Point {
        let last = self.spine.len() - 1;
        let want = along * self.length();
        let i = self.far.partition_point(|far| *far < want).clamp(1, last);
        let (a, b) = (self.spine[i - 1], self.spine[i]);
        let part = (want - self.far[i - 1]) / (self.far[i] - self.far[i - 1]).max(1e-4);
        // The direction of a longer piece, so that the body bends softly.
        let (from, to) = (self.spine[i.saturating_sub(9)], self.spine[(i + 8).min(last)]);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        // The back is always up.
        let up = if self.spine[0].0 > self.spine[last].0 { -1. } else { 1. };
        let out = across * self.length() * self.fat * up / dx.hypot(dy).max(1e-4);
        (a.0 + (b.0 - a.0) * part + dy * out, a.1 + (b.1 - a.1) * part - dx * out)
    }

    fn closed(&self, points: impl IntoIterator<Item = Point>) -> BezPath {
        let points: Vec<_> = points.into_iter().map(|point| self.place(point)).collect();
        shape(&points)
    }
}

/// The parts of a salmon.
pub(crate) struct Salmon {
    /// The body with its tail.
    pub body: BezPath,
    pub fins: Vec<BezPath>,
    pub side_fin: BezPath,
    /// The dark back and the pale belly.
    pub back: BezPath,
    pub belly: BezPath,
    pub gill: Vec<Point>,
    pub eye: Point,
}

pub(crate) fn salmon(pose: &Pose) -> Salmon {
    let (back, belly) = (smooth(&BACK, false, 6), smooth(&BELLY, false, 6));
    let edge = [&BACK[..], &TAIL, &BELLY].concat();
    // Both bands end before the tail.
    let ends = |along: f32| {
        let u = ((along - 0.72) / 0.28).clamp(0., 1.);
        1. - u * u * (3. - 2. * u)
    };
    let low =
        |along: f32| belly.iter().find(|point| point.0 <= along).map_or(-0.012, |point| point.1);
    let band = |from: f32, to: f32| {
        let level = |point: &Point, part: f32| {
            let foot = low(point.0);
            (point.0, foot + (point.1 - foot) * part)
        };
        let inner = back.iter().rev().map(|point| {
            let part = from + (to - from) * ends(point.0);
            level(point, part)
        });
        pose.closed(back.iter().map(|point| level(point, from)).chain(inner))
    };
    Salmon {
        body: pose.closed(smooth(&edge, false, 6)),
        fins: FINS.iter().map(|fin| pose.closed(smooth(fin, true, 6))).collect(),
        side_fin: pose.closed(smooth(&SIDE_FIN, true, 6)),
        back: band(1., 0.74),
        belly: band(0., 0.36),
        gill: smooth(&GILL, false, 6).into_iter().map(|point| pose.place(point)).collect(),
        eye: pose.place(EYE),
    }
}

/// A place for a spot on the back, for two numbers from 0 to 1.
pub(crate) fn spot(along: f32, down: f32) -> Point {
    let along = 0.2 + along * 0.68;
    let top = BACK.windows(2).find(|two| two[1].0 >= along).map_or(0.05, |two| {
        two[0].1 + (two[1].1 - two[0].1) * (along - two[0].0) / (two[1].0 - two[0].0)
    });
    (along, top * 0.86 * (1. - down * down * 1.05))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_back_is_up_in_both_directions() {
        for spine in [[(0., 0.), (50., 0.), (100., 0.)], [(100., 0.), (50., 0.), (0., 0.)]] {
            let pose = Pose::new(&spine, 1.);
            assert!((pose.length() - 100.).abs() < 0.1);
            assert!(pose.place((0.35, 0.112)).1 < -10., "{spine:?}");
            assert!(pose.place((0.38, -0.114)).1 > 10., "{spine:?}");
        }
    }
}

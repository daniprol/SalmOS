//! Draws only what is different from the last picture. The same drawing runs twice: first the canvas only
//! notes what would be drawn and where, then it draws what lies in the part that differs.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use vello_cpu::kurbo::{BezPath, PathEl, Rect as KRect};

use crate::skin::Fill;

/// More parts than this become one.
const MOST_PARTS: usize = 8;

/// What the canvas does with each shape, letter and picture.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Draws,
    Notes,
    /// Only what touches the parts that differ.
    DrawsParts,
}

/// Something that was drawn: what it was, and the pixels that it can touch.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Mark {
    what: u64,
    place: KRect,
}

#[derive(Default)]
pub(super) struct Changed {
    pub mode: Mode,
    /// The parts that differ from the last picture, in screen pixels.
    pub parts: Vec<KRect>,
    now: Vec<Mark>,
    last: Vec<Mark>,
    /// The clips and other states that are open, as one number, and where they let something through.
    open: Vec<(u64, KRect)>,
}

impl Changed {
    /// Whether to draw this now. `what` has to say everything about how it looks.
    pub fn wants(&mut self, place: KRect, what: impl FnOnce(&mut DefaultHasher)) -> bool {
        match self.mode {
            Mode::Draws => true,
            Mode::DrawsParts => self.parts.iter().any(|part| place.overlaps(*part)),
            Mode::Notes => {
                let (state, limit) =
                    self.open.last().copied().unwrap_or((0, KRect::new(-1e9, -1e9, 1e9, 1e9)));
                let place = place.intersect(limit);
                if place.width() > 0. && place.height() > 0. {
                    let mut hasher = DefaultHasher::new();
                    state.hash(&mut hasher);
                    what(&mut hasher);
                    self.now.push(Mark { what: hasher.finish(), place });
                }
                false
            }
        }
    }

    /// A clip or a state begins. Returns whether the canvas has to do it.
    pub fn opens(&mut self, place: Option<KRect>, what: impl FnOnce(&mut DefaultHasher)) -> bool {
        if self.mode == Mode::Notes {
            let (state, limit) =
                self.open.last().copied().unwrap_or((0, KRect::new(-1e9, -1e9, 1e9, 1e9)));
            let mut hasher = DefaultHasher::new();
            state.hash(&mut hasher);
            what(&mut hasher);
            let limit = place.map_or(limit, |place| place.intersect(limit));
            self.open.push((hasher.finish(), limit));
        }
        self.mode != Mode::Notes
    }

    pub fn closes(&mut self) -> bool {
        if self.mode == Mode::Notes {
            self.open.pop();
        }
        self.mode != Mode::Notes
    }

    pub fn start(&mut self) {
        self.mode = Mode::Notes;
        self.now.clear();
        self.open.clear();
    }

    /// Compares what was noted with the last picture.
    pub fn compare(&mut self, sheet: KRect) {
        let (now, last) = without_same_ends(&self.now, &self.last);
        let key = |mark: &Mark| {
            (
                mark.what,
                [mark.place.x0, mark.place.y0, mark.place.x1, mark.place.y1].map(f64::to_bits),
            )
        };
        let (in_now, in_last): (HashSet<_>, HashSet<_>) =
            (now.iter().map(key).collect(), last.iter().map(key).collect());
        let mut parts = Vec::new();
        let (mut kept, mut kept_last) = (Vec::new(), Vec::new());
        for mark in now {
            if in_last.contains(&key(mark)) {
                kept.push(*mark)
            } else {
                add(&mut parts, mark.place)
            }
        }
        for mark in last {
            if in_now.contains(&key(mark)) {
                kept_last.push(*mark)
            } else {
                add(&mut parts, mark.place)
            }
        }
        // What is the same but in another order can cover something else now.
        let (kept, kept_last) = without_same_ends(&kept, &kept_last);
        kept.iter().chain(kept_last).for_each(|mark| add(&mut parts, mark.place));
        std::mem::swap(&mut self.now, &mut self.last);
        parts.iter_mut().for_each(|part| *part = part.intersect(sheet));
        parts.retain(|part| part.width() > 0. && part.height() > 0.);
        self.parts = parts;
    }
}

fn without_same_ends<'a>(a: &'a [Mark], b: &'a [Mark]) -> (&'a [Mark], &'a [Mark]) {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[start..], &b[start..]);
    let end = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
    (&a[..a.len() - end], &b[..b.len() - end])
}

/// Adds a part. Those that are close together become one.
fn add(parts: &mut Vec<KRect>, mut new: KRect) {
    new = new.expand();
    while let Some(at) = parts.iter().position(|part| {
        let both = part.union(new);
        both.area() <= (part.area() + new.area()) * 1.3 + 4000.
    }) {
        new = new.union(parts.swap_remove(at));
    }
    parts.push(new);
    if parts.len() > MOST_PARTS {
        let all = parts.iter().fold(new, |all, part| all.union(*part));
        *parts = vec![all];
    }
}

pub(super) fn hash_path(path: &BezPath, hasher: &mut DefaultHasher) {
    for part in path.elements() {
        let mut points = |all: &[vello_cpu::kurbo::Point]| {
            for point in all {
                (point.x.to_bits(), point.y.to_bits()).hash(hasher);
            }
        };
        match part {
            PathEl::MoveTo(a) | PathEl::LineTo(a) => points(&[*a]),
            PathEl::QuadTo(a, b) => points(&[*a, *b]),
            PathEl::CurveTo(a, b, c) => points(&[*a, *b, *c]),
            PathEl::ClosePath => {}
        }
    }
}

pub(super) fn bits(all: &[f32], hasher: &mut DefaultHasher) {
    all.iter().for_each(|it| it.to_bits().hash(hasher));
}

pub(super) fn hash_fill(fill: &Fill, hasher: &mut DefaultHasher) {
    match fill {
        Fill::Solid(color) => color.hash(hasher),
        _ => format!("{fill:?}").hash(hasher),
    }
}

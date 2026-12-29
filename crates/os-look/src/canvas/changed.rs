//! Finds out what is different from the last picture. The canvas notes everything that it would draw, and what
//! is not in the notes of the last picture, or only there, is a part of the sheet to draw again.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use vello_cpu::Pixmap;
use vello_cpu::kurbo::{BezPath, PathEl, Point, Rect as KRect};

use crate::skin::Fill;

/// More parts than this become one, because each shape has to look at all of them.
const MOST_PARTS: usize = 8;
/// So many pixels that didn't change can be drawn again to have a part less.
const SPARE: f64 = 4000.;

/// What the canvas does with each shape, text and picture.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Draws,
    /// Nothing is drawn yet.
    Notes,
    /// Only what touches the parts that differ.
    DrawsParts,
}

/// Something on the sheet: its look as a number, and the screen pixels that it can touch.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Mark {
    look: u64,
    /// Left, top, right and bottom, as bits, so that they can be compared.
    place: [u64; 4],
}

/// What is around the shapes that are noted: a clip or a layer.
#[derive(Clone, Copy)]
struct Around {
    look: u64,
    /// Nothing outside of it can be seen.
    limit: KRect,
}

#[derive(Default)]
pub(super) struct Changed {
    pub mode: Mode,
    /// Where the sheet differs from the last picture, in whole screen pixels.
    pub parts: Vec<KRect>,
    /// See [`super::Canvas::sharp`].
    pub is_sharp: bool,
    now: Notes,
    last: Notes,
    around: Vec<Around>,
}

#[derive(Default)]
struct Notes {
    marks: Vec<Mark>,
    /// Pictures are known by their address. No other one can get it while they are here.
    pictures: Vec<Arc<Pixmap>>,
}

impl Changed {
    /// Whether to draw this now. `look` has to tell everything that changes how it looks, except its place.
    pub fn wants(
        &mut self,
        kind: &str,
        place: KRect,
        look: impl FnOnce(&mut DefaultHasher),
    ) -> bool {
        match self.mode {
            Mode::Draws => true,
            Mode::DrawsParts => self.parts.iter().any(|part| place.overlaps(*part)),
            Mode::Notes => {
                let Around { look, limit } = self.inside(kind, Some(place), look);
                if limit.width() > 0. && limit.height() > 0. {
                    self.now.marks.push(Mark { look, place: bits_of(limit) });
                }
                false
            }
        }
    }

    /// Everything until [`Changed::closes`] is inside of something. Returns whether to draw that now. Without a
    /// `place` it reaches as far as what is around it.
    pub fn opens(
        &mut self,
        kind: &str,
        place: Option<KRect>,
        look: impl FnOnce(&mut DefaultHasher),
    ) -> bool {
        if self.mode == Mode::Notes {
            let inside = self.inside(kind, place, look);
            self.around.push(inside);
        }
        self.mode != Mode::Notes
    }

    pub fn closes(&mut self) -> bool {
        if self.mode == Mode::Notes {
            self.around.pop();
        }
        self.mode != Mode::Notes
    }

    /// The same as [`Changed::wants`] for a picture that never changes.
    pub fn wants_picture(&mut self, place: KRect, picture: &Arc<Pixmap>, smooth: bool) -> bool {
        if self.mode == Mode::Notes {
            self.now.pictures.push(picture.clone());
        }
        self.wants("picture", place, |it| (Arc::as_ptr(picture), smooth).hash(it))
    }

    fn inside(
        &self,
        kind: &str,
        place: Option<KRect>,
        look: impl FnOnce(&mut DefaultHasher),
    ) -> Around {
        let around = self.around.last();
        let mut hasher = DefaultHasher::new();
        (kind, place.map(bits_of), self.is_sharp, around.map(|it| it.look)).hash(&mut hasher);
        look(&mut hasher);
        let limits = [place, around.map(|it| it.limit)].into_iter().flatten();
        let limit = limits.reduce(|a, b| a.intersect(b));
        Around { look: hasher.finish(), limit: limit.unwrap_or(EVERYWHERE) }
    }

    pub fn start(&mut self) {
        self.mode = Mode::Notes;
        self.last = std::mem::take(&mut self.now);
        self.around.clear();
    }

    /// Finds the parts of the sheet that differ, after everything was noted.
    pub fn compare(&mut self, sheet: KRect) {
        let last = std::mem::take(&mut self.last);
        let (now, last) = without_same_ends(&self.now.marks, &last.marks);
        let (in_now, in_last): (HashSet<_>, HashSet<_>) =
            (now.iter().collect(), last.iter().collect());
        let (kept, new): (Vec<Mark>, Vec<Mark>) = now.iter().partition(|it| in_last.contains(it));
        let (stayed, gone): (Vec<Mark>, Vec<Mark>) =
            last.iter().partition(|it| in_now.contains(it));
        // What is the same but in another order can cover something else now.
        let (kept, stayed) = without_same_ends(&kept, &stayed);
        let mut parts = Vec::new();
        for mark in new.iter().chain(&gone).chain(kept).chain(stayed) {
            let [x0, y0, x1, y1] = mark.place.map(f64::from_bits);
            let part = KRect::new(x0, y0, x1, y1).expand().intersect(sheet);
            if part.width() > 0. && part.height() > 0. {
                add(&mut parts, part);
            }
        }
        self.parts = parts;
    }
}

const EVERYWHERE: KRect = KRect::new(-1e9, -1e9, 1e9, 1e9);

fn without_same_ends<'a>(a: &'a [Mark], b: &'a [Mark]) -> (&'a [Mark], &'a [Mark]) {
    let start = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let (a, b) = (&a[start..], &b[start..]);
    let end = a.iter().rev().zip(b.iter().rev()).take_while(|(a, b)| a == b).count();
    (&a[..a.len() - end], &b[..b.len() - end])
}

/// Adds a part. Those that are close together become one.
fn add(parts: &mut Vec<KRect>, mut new: KRect) {
    let is_close = |a: KRect, b: KRect| a.union(b).area() <= (a.area() + b.area()) * 1.3 + SPARE;
    while let Some(at) = parts.iter().position(|part| is_close(*part, new)) {
        new = new.union(parts.swap_remove(at));
    }
    parts.push(new);
    if parts.len() > MOST_PARTS {
        *parts = vec![parts.iter().fold(new, |all, part| all.union(*part))];
    }
}

fn bits_of(place: KRect) -> [u64; 4] {
    // Without a minus before zero, which is the same place.
    [place.x0, place.y0, place.x1, place.y1].map(|it| (it + 0.).to_bits())
}

pub(super) fn hash_all(numbers: &[f32], hasher: &mut DefaultHasher) {
    numbers.iter().for_each(|it| it.to_bits().hash(hasher));
}

pub(super) fn hash_path(path: &BezPath, hasher: &mut DefaultHasher) {
    let mut add = |kind: u8, points: &[Point]| {
        kind.hash(hasher);
        points.iter().for_each(|it| (it.x.to_bits(), it.y.to_bits()).hash(hasher));
    };
    for element in path {
        match element {
            PathEl::MoveTo(a) => add(0, &[a]),
            PathEl::LineTo(a) => add(1, &[a]),
            PathEl::QuadTo(a, b) => add(2, &[a, b]),
            PathEl::CurveTo(a, b, c) => add(3, &[a, b, c]),
            PathEl::ClosePath => add(4, &[]),
        }
    }
}

pub(super) fn hash_fill(fill: &Fill, hasher: &mut DefaultHasher) {
    match fill {
        Fill::Solid(color) => color.hash(hasher),
        // Few boxes have another one.
        _ => format!("{fill:?}").hash(hasher),
    }
}

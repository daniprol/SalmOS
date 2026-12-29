//! Shadows of boxes. A blurred one takes a formula for each pixel, so it is drawn once and kept as a picture.

use std::hash::Hash;
use std::sync::Arc;

use vello_cpu::kurbo::{Rect as KRect, Shape};
use vello_cpu::{Pixmap, RenderContext, RenderSettings, Resources};

use super::changed::hash_all;
use super::{Canvas, Radii, Rect, paint};
use crate::skin::{Fill, Rgba, Shadow};

/// How far a blur reaches, as a multiple of its strength.
const REACH: f32 = 2.5;

/// The blurred shadows that were drawn last, with the newest at the end.
pub(super) type Shadows = Vec<(Blurred, Arc<Pixmap>)>;

/// A blurred shadow in screen pixels, without its place. The sides of a large one look the same everywhere between
/// two corners, so its size is only large enough for the corners and one pixel between them.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Blurred {
    size: (f64, f64),
    radius: f32,
    blur: f32,
    color: Rgba,
}

impl Blurred {
    /// How far it goes beyond its box.
    fn reach(self) -> f64 {
        (self.blur * REACH).ceil() as f64
    }

    /// From the outer end of the shadow to where neither the blur nor the round corner can be seen anymore.
    fn corner(self) -> f64 {
        self.reach() * 3. + self.radius.ceil() as f64
    }

    fn draw(self) -> Pixmap {
        let (w, h) = self.size;
        let settings = RenderSettings { num_threads: 0, ..Default::default() };
        let mut ctx = RenderContext::new_with(w as u16, h as u16, settings);
        let place = KRect::new(0., 0., w, h).inset(-self.reach());
        ctx.set_paint(paint(self.color));
        ctx.fill_blurred_rounded_rect(&place, self.radius, self.blur);
        ctx.flush();
        let mut drawn = Pixmap::new(w as u16, h as u16);
        ctx.render(&mut drawn, &mut Resources::new());
        drawn
    }
}

/// The parts of a side that is `long` on the sheet and `short` in the picture, each as start and length in both.
fn parts(long: f64, short: f64) -> Vec<[f64; 4]> {
    if long == short {
        return vec![[0., long, 0., short]];
    }
    let corner = (short - 1.) / 2.;
    vec![
        [0., corner, 0., corner],
        [corner, long - corner * 2., corner, 1.],
        [long - corner, corner, corner + 1., corner],
    ]
}

impl Canvas {
    pub(super) fn shadow(&mut self, r: Rect, radii: Radii, s: &Shadow) {
        if s.inset {
            return self.shadow_inside(r, radii, s);
        }
        let r = r.grow(s.spread).shift(s.x, s.y);
        if s.blur == 0. {
            let radii = radii.map(|v| if v > 0. { v + s.spread } else { 0. });
            return self.fill_shape(r, radii, &Fill::Solid(s.color));
        }
        let mut blurred = Blurred {
            size: (0., 0.),
            radius: (radii[0] + s.spread).max(0.) * self.scale,
            blur: s.blur * self.scale / 2.,
            color: s.color,
        };
        let place = self.snap(r).inflate(blurred.reach(), blurred.reach());
        let most = blurred.corner() * 2. + 1.;
        blurred.size = (place.width().min(most), place.height().min(most));
        let look = |it: &mut _| {
            hash_all(&[blurred.radius, blurred.blur], it);
            s.color.hash(it);
        };
        if self.changed.wants("shadow", place, look) {
            let picture = self.kept_shadow(blurred);
            for [y, h, from_y, from_h] in parts(place.height(), blurred.size.1) {
                for [x, w, from_x, from_w] in parts(place.width(), blurred.size.0) {
                    let to = KRect::from_origin_size((place.x0 + x, place.y0 + y), (w, h));
                    let from = KRect::from_origin_size((from_x, from_y), (from_w, from_h));
                    self.fill_with(to, &picture, from, false);
                }
            }
        }
    }

    fn kept_shadow(&mut self, blurred: Blurred) -> Arc<Pixmap> {
        let known = self.shadows.iter().position(|(known, _)| *known == blurred);
        let kept = known.map(|at| self.shadows.remove(at));
        let kept = kept.unwrap_or_else(|| (blurred, Arc::new(blurred.draw())));
        let picture = kept.1.clone();
        self.shadows.push(kept);
        // All together have at most as many pixels as the sheet, or there is only the newest one.
        let most = pixels(&self.pix);
        let mut sum = self.shadows.iter().map(|(_, picture)| pixels(picture)).sum::<usize>();
        while sum > most && self.shadows.len() > 1 {
            sum -= pixels(&self.shadows.remove(0).1);
        }
        picture
    }

    fn shadow_inside(&mut self, r: Rect, radii: Radii, s: &Shadow) {
        let k = self.scale;
        let look = |it: &mut _| {
            hash_all(&radii, it);
            hash_all(&[s.x, s.y, s.blur, s.spread], it);
            s.color.hash(it);
        };
        let place = self.snap(r);
        if !self.changed.wants("shadow inside", place, look) {
            return;
        }
        let hole = self.snap(r.inset(s.spread).shift(s.x, s.y));
        let p = self.rounded(r, radii).to_path(0.1);
        self.ctx.set_paint(paint(s.color));
        self.ctx.fill_blurred_rounded_rect_in(
            &p,
            &hole,
            ((radii[0] - s.spread).max(0.)) * k,
            s.blur * k / 2.,
            true,
        );
    }
}

fn pixels(picture: &Pixmap) -> usize {
    usize::from(picture.width()) * usize::from(picture.height())
}

//! Pictures that are as large as their space allows, such as a photo or a page. Making one smaller
//! takes some milliseconds, so the sheet keeps the result while the picture is on the screen.

use std::sync::Arc;

use image::RgbaImage;
use image::imageops::{FilterType, resize};
use os_core::{PictureFit, UiNode};
use os_look::Canvas;
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{PixelMetadata, Pixmap};

use super::Painter;
use crate::ui::layout::{Parts, Placed, ScreenLayout};
use crate::ui::rect::{Rect, centered};

/// Agents can write any size. A larger picture is not drawn.
const MAX_PIXELS: u32 = 1 << 24;

/// A picture in the size that it has on the screen.
pub struct Photo {
    pixels: Vec<u32>,
    size: (u32, u32),
    drawn: Arc<Pixmap>,
}

impl Painter<'_> {
    pub(super) fn photo(&mut self, placed: &Placed) {
        let Some((pixels, place, size)) = to_draw(placed, self.ui.c.scale) else { return };
        if let Some(photo) = self.photos.iter().find(|photo| photo.is(pixels, size)) {
            self.ui.picture_edge(place.into());
            self.ui.c.stamp(place.into(), &photo.drawn, true);
        }
    }
}

impl Photo {
    fn is(&self, pixels: &[u32], size: (u32, u32)) -> bool {
        self.size == size && self.pixels == pixels
    }
}

/// Prepares the pictures of this layout, and forgets those that are gone.
pub fn prepare(photos: &mut Vec<Photo>, layout: &ScreenLayout, canvas: &Canvas) {
    let mut known = std::mem::take(photos);
    for placed in layout.windows.iter().flatten() {
        let Some((pixels, _, size)) = to_draw(placed, canvas.scale) else { continue };
        let old = known.iter().position(|photo| photo.is(pixels, size));
        let photo = old.map(|index| known.swap_remove(index));
        photos.extend(photo.or_else(|| {
            let drawn = Arc::new(shrink(pixels, whole_size(placed)?, size)?);
            Some(Photo { pixels: pixels.to_vec(), size, drawn })
        }));
    }
}

fn whole_size(placed: &Placed) -> Option<(u32, u32)> {
    let UiNode::BitmapBox { w, h, .. } = *placed.node else { return None };
    Some((w, h))
}

/// The pixels of a picture, its place, and how many pixels of the screen to prepare for it.
fn to_draw<'a>(placed: &'a Placed, scale: f32) -> Option<(&'a [u32], Rect, (u32, u32))> {
    let UiNode::BitmapBox { w, h, pixels, .. } = &*placed.node else { return None };
    let place = picture_place(placed)?;
    // The canvas enlarges by itself.
    let side = |shown: i32, whole: u32| (shown as f32 * scale).min(whole as f32).max(1.0) as u32;
    Some((pixels, place, (side(place.w, *w), side(place.h, *h))))
}

/// Where a picture is that is as large as its space allows.
pub fn picture_place(placed: &Placed) -> Option<Rect> {
    let UiNode::BitmapBox { w, h, fit, .. } = &*placed.node else { return None };
    let count = w.saturating_mul(*h);
    let is_ground = matches!(placed.parts, Parts::Around);
    if is_ground || *fit == PictureFit::None || count == 0 || count > MAX_PIXELS {
        return None;
    }
    let (frame, w, h) = (placed.rect, *w as f32, *h as f32);
    let zoom = (frame.w as f32 / w).min(frame.h as f32 / h);
    let zoom = if *fit == PictureFit::Page { zoom.min(1.0) } else { frame.w as f32 / w };
    let (shown_w, shown_h) = ((w * zoom).round() as i32, (h * zoom).round() as i32);
    let y = frame.y + centered(frame.h, shown_h).max(0);
    let place = Rect::new(frame.x + centered(frame.w, shown_w), y, shown_w, shown_h);
    (place.w > 0 && place.h > 0).then_some(place)
}

/// Missing pixels are empty and extra ones are ignored.
fn shrink(pixels: &[u32], (width, height): (u32, u32), (w, h): (u32, u32)) -> Option<Pixmap> {
    let (w16, h16) = (u16::try_from(w).ok()?, u16::try_from(h).ok()?);
    let mut rgba: Vec<u8> = pixels
        .iter()
        .flat_map(|pixel| {
            let [_, red, green, blue] = pixel.to_be_bytes();
            [red, green, blue, 255]
        })
        .collect();
    rgba.resize(width as usize * height as usize * 4, 0);
    let picture = RgbaImage::from_raw(width, height, rgba)?;
    let small = resize(&picture, w, h, FilterType::Triangle);
    let metadata = PixelMetadata::new(ImageAlphaType::Alpha, true);
    Some(Pixmap::from_parts(small.into_raw(), w16, h16, metadata))
}

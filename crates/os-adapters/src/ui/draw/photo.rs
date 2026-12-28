//! Pictures that are as large as their space allows, such as a photo or a page, and those in documents. Making one smaller
//! takes some milliseconds, so the sheet keeps the result while the picture is on the screen.

use std::sync::Arc;

use image::RgbaImage;
use image::imageops::{FilterType, resize};
use os_core::{Picture, PictureFit, PictureInText, UiNode};
use os_look::Canvas;
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{PixelMetadata, Pixmap};

use super::Painter;
use crate::ui::layout::{Parts, Placed, ScreenLayout};
use crate::ui::rect::{Rect, centered};

/// Agents can write any size. A larger picture is not drawn.
const MAX_PIXELS: u32 = 1 << 24;
/// By how many pixels a side can differ from the exact one, because there are no parts of pixels.
const LEFT_OVER: f32 = 2.0;

/// A picture in the size that it has on the screen.
pub struct Photo {
    pixels: Pixels,
    size: (u32, u32),
    drawn: Arc<Pixmap>,
}

/// What it was made from.
enum Pixels {
    Copied(Vec<u32>),
    /// Those of a document don't change.
    Shared(Arc<Picture>),
}

/// What to draw.
struct Wanted<'a> {
    pixels: &'a [u32],
    /// How many there are.
    whole: (u32, u32),
    place: Rect,
    /// How many pixels of the screen to prepare for it.
    size: (u32, u32),
    shared: Option<&'a Arc<Picture>>,
}

impl Painter<'_> {
    pub(super) fn photo(&mut self, placed: &Placed) {
        let Some(wanted) = on_its_own(placed, self.ui.canvas.scale) else { return };
        if self.photos.iter().any(|photo| photo.is(&wanted)) {
            self.ui.picture_edge(wanted.place.into());
            self.stamp(&wanted);
        }
    }

    pub(super) fn photo_in_text(&mut self, picture: &PictureInText, place: Rect) {
        self.stamp(&in_text(picture, place, self.ui.canvas.scale));
    }

    fn stamp(&mut self, wanted: &Wanted) {
        if let Some(photo) = self.photos.iter().find(|photo| photo.is(wanted)) {
            let place = exact(wanted.place, wanted.size, self.ui.canvas.scale);
            self.ui.canvas.stamp(place, &photo.drawn, true);
        }
    }
}

impl Photo {
    fn is(&self, wanted: &Wanted) -> bool {
        let is_same = || match (&self.pixels, wanted.shared) {
            (Pixels::Shared(mine), Some(shared)) => Arc::ptr_eq(mine, shared) || mine == shared,
            (Pixels::Copied(mine), None) => mine == wanted.pixels,
            _ => false,
        };
        self.size == wanted.size && is_same()
    }

    fn new(wanted: &Wanted) -> Option<Self> {
        let drawn = Arc::new(shrink(wanted.pixels, wanted.whole, wanted.size)?);
        let copied = || Pixels::Copied(wanted.pixels.to_vec());
        let pixels = wanted.shared.map_or_else(copied, |it| Pixels::Shared(it.clone()));
        Some(Photo { pixels, size: wanted.size, drawn })
    }
}

/// Prepares the pictures of this layout, and forgets those that are gone.
pub fn prepare(photos: &mut Vec<Photo>, layout: &ScreenLayout, canvas: &Canvas) {
    let mut known = std::mem::take(photos);
    for placed in layout.windows.iter().flatten() {
        let of_document = in_document(placed).map(|(it, place)| in_text(it, place, canvas.scale));
        for wanted in on_its_own(placed, canvas.scale).into_iter().chain(of_document) {
            // A document can have the same picture many times.
            if photos.iter().any(|photo| photo.is(&wanted)) {
                continue;
            }
            let old = known.iter().position(|photo| photo.is(&wanted));
            let photo = old.map(|index| known.swap_remove(index));
            photos.extend(photo.or_else(|| Photo::new(&wanted)));
        }
    }
}

fn on_its_own<'a>(placed: &'a Placed, scale: f32) -> Option<Wanted<'a>> {
    let UiNode::BitmapBox { w, h, pixels, .. } = &*placed.node else { return None };
    let place = picture_place(placed)?;
    let whole = (*w, *h);
    Some(Wanted { pixels, whole, place, size: on_screen(place, whole, scale), shared: None })
}

fn in_text(it: &PictureInText, place: Rect, scale: f32) -> Wanted<'_> {
    let whole = (it.picture.w, it.picture.h);
    let (pixels, size) = (&it.picture.pixels, on_screen(place, whole, scale));
    Wanted { pixels, whole, place, size, shared: Some(&it.picture) }
}

/// How many pixels of the screen to prepare for a picture.
fn on_screen(place: Rect, whole: (u32, u32), scale: f32) -> (u32, u32) {
    let side = |shown: i32, whole: u32| match shown as f32 * scale {
        // The canvas enlarges by itself. The last pixel of a page can be only partly there.
        side if side > whole as f32 - LEFT_OVER => whole,
        side => side.max(1.0) as u32,
    };
    (side(place.w, whole.0), side(place.h, whole.1))
}

/// The pictures of a document that show, and where.
fn in_document<'a>(placed: &'a Placed) -> impl Iterator<Item = (&'a PictureInText, Rect)> {
    let part = match &placed.parts {
        Parts::Document(part) => Some(part),
        _ => None,
    };
    let pictures = match &*placed.node {
        UiNode::Document { seen: Some(seen), .. } => &*seen.pictures,
        _ => &[],
    };
    let rows = part.into_iter().flat_map(|part| part.rows.iter().map(move |row| (part, row)));
    let shown = rows
        .filter(|(part, row)| row.rect.bottom() > part.view.y && row.rect.y < part.view.bottom());
    shown
        .flat_map(|(_, row)| row.pictures())
        .filter_map(|(at, place)| Some((pictures.get(at)?, place)))
}

/// The place in which each prepared pixel is one of the screen, so that letters stay sharp. When the picture
/// is enlarged, that is `place`.
fn exact(place: Rect, (w, h): (u32, u32), scale: f32) -> os_look::Rect {
    let is_close = |side: i32, real: u32| (side as f32 * scale - real as f32).abs() < LEFT_OVER;
    let Rect { x, y, .. } = place;
    if !is_close(place.w, w) || !is_close(place.h, h) {
        return place.into();
    }
    os_look::canvas::rect(x as f32, y as f32, w as f32 / scale, h as f32 / scale)
}

/// Where a picture is that is as large as its space allows.
pub fn picture_place(placed: &Placed) -> Option<Rect> {
    let UiNode::BitmapBox { w, h, fit, id, .. } = &*placed.node else { return None };
    let count = w.saturating_mul(*h);
    let is_ground = matches!(placed.parts, Parts::Around);
    if is_ground || *fit == PictureFit::None || count == 0 || count > MAX_PIXELS {
        return None;
    }
    // A web page was drawn for this space, so it has more pixels on a sharper screen. Only right after the
    // space has changed is it another one.
    let is_page = !id.is_empty();
    if is_page && has_shape_of(placed.rect, (*w, *h)) {
        return Some(placed.rect);
    }
    let (frame, w, h) = (placed.rect, *w as f32, *h as f32);
    let zoom = (frame.w as f32 / w).min(frame.h as f32 / h);
    let zoom = if is_page {
        zoom
    } else if *fit == PictureFit::Page {
        zoom.min(1.0)
    } else {
        frame.w as f32 / w
    };
    let (shown_w, shown_h) = ((w * zoom).round() as i32, (h * zoom).round() as i32);
    let y = frame.y + centered(frame.h, shown_h).max(0);
    let place = Rect::new(frame.x + centered(frame.w, shown_w), y, shown_w, shown_h);
    (place.w > 0 && place.h > 0).then_some(place)
}

/// Whether a picture fills this space at some scale, apart from a part of a pixel at the edges.
fn has_shape_of(space: Rect, (w, h): (u32, u32)) -> bool {
    let (space_w, space_h) = (i64::from(space.w), i64::from(space.h));
    let difference = i64::from(w) * space_h - i64::from(h) * space_w;
    space_w > 0 && space_h > 0 && difference.abs() <= space_w + space_h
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
    let small = match (width, height) == (w, h) {
        true => picture,
        false => resize(&picture, w, h, FilterType::Triangle),
    };
    let metadata = PixelMetadata::new(ImageAlphaType::Alpha, true);
    Some(Pixmap::from_parts(small.into_raw(), w16, h16, metadata))
}

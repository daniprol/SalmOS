//! The pictures of a Word file as pixels. Like everything that comes from such a file, this runs in a program of its own.

use std::sync::Arc;

use os_core::{OsError, Picture, PictureInText};
use os_docx::Found;

use super::MAX_SIDE;
use super::decode::{opened, picture};

/// More pixels than it has on the page, for sharp screens and for paper.
const SHARPER: f32 = 2.0;

/// All pictures together have at most `most` pixels. One that is broken, or of a kind that nobody here knows, is left
/// out.
pub fn read(file: &[u8], most: u32) -> Result<Vec<PictureInText>, OsError> {
    let found = os_docx::pictures(file)?;
    let wanted = |it: &Found| it.w as f32 * it.h as f32 * SHARPER * SHARPER;
    let all: f32 = found.iter().map(wanted).sum();
    let scale = SHARPER * (most as f32 / all.max(1.0)).sqrt().min(1.0);
    Ok(found.iter().filter_map(|it| shown(it, scale)).collect())
}

pub(super) fn shown(it: &Found, scale: f32) -> Option<PictureInText> {
    let (image, is_photo) = opened(&it.file).ok()?;
    let (w, h) = (image.width() as f32, image.height() as f32);
    let [left, top, right, bottom] = it.cut;
    let part = image.crop_imm(
        (w * left) as u32,
        (h * top) as u32,
        (w * (1.0 - left - right)) as u32,
        (h * (1.0 - top - bottom)) as u32,
    );
    if part.width() == 0 || part.height() == 0 {
        return None;
    }
    let side = |side: u32| ((side as f32 * scale) as u32).clamp(1, MAX_SIDE);
    let (most_w, most_h) = (side(it.w), side(it.h));
    let is_larger = part.width() > most_w || part.height() > most_h;
    let picture: Picture = picture(&if is_larger { part.thumbnail(most_w, most_h) } else { part });
    let &Found { letter, w, h, is_alone, .. } = it;
    Some(PictureInText { letter, w, h, is_alone, is_photo, picture: Arc::new(picture) })
}

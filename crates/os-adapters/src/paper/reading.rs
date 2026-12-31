//! What is in the bytes of a PDF or a photo. This runs in a program of its own, so it may crash.

use std::time::{Duration, Instant};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use hayro::hayro_interpret::InterpreterCache;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, RgbImage};
use os_core::{Paper, Picture, PictureForModel, Want, tr};

use super::words::words_of;
use crate::picture::decode::{draw_page, is_pdf, open_pdf, opened, picture};

/// The longest side of a picture for a model. Small print on a page is still sharp, and no provider makes it much smaller.
const MAX_SIDE: u32 = 1600;
/// From 1 to 100.
const QUALITY: u8 = 82;
/// So many pages without words are shown at once. Each costs about as much as two pages of text.
const MAX_SCANS: usize = 8;
/// A book can have thousands of pages. After this time, the rest of them is left out.
const TIME_FOR_WORDS: Duration = Duration::from_secs(12);

/// The error is a sentence for the person.
pub fn read(file: Vec<u8>, want: Want) -> Result<Paper, String> {
    if is_pdf(&file) {
        return pdf(file, want);
    }
    if want == Want::Words {
        return Err(tr("a picture has no text to read").into());
    }
    let (image, _) = opened(&file)?;
    let is_large = image.width().max(image.height()) > MAX_SIDE;
    let image = if is_large { image.thumbnail(MAX_SIDE, MAX_SIDE) } else { image };
    Ok(Paper { pages: 1, pictures: vec![(0, for_model(picture(&image))?)], words: Vec::new() })
}

fn pdf(file: Vec<u8>, want: Want) -> Result<Paper, String> {
    let pdf = open_pdf(file)?;
    let sheets = pdf.pages();
    let mut paper = Paper { pages: sheets.len(), ..Paper::default() };
    let look = |page: usize| for_model(draw_page(&sheets[page], MAX_SIDE));
    if let Want::Page(page) = want {
        if page >= paper.pages {
            return Err(tr("this PDF has no such page").into());
        }
        paper.pictures.push((page, look(page)?));
        return Ok(paper);
    }
    let (start, cache) = (Instant::now(), InterpreterCache::new());
    for (page, sheet) in sheets.iter().enumerate() {
        if start.elapsed() > TIME_FOR_WORDS {
            break;
        }
        let words = words_of(sheet, &cache);
        let is_scan = words.is_empty();
        paper.words.push(words);
        if is_scan && want == Want::WordsOrPictures && paper.pictures.len() < MAX_SCANS {
            paper.pictures.push((page, look(page)?));
        }
    }
    Ok(paper)
}

fn for_model(picture: Picture) -> Result<PictureForModel, String> {
    let Picture { w, h, pixels } = picture;
    let rgb = pixels.iter().flat_map(|pixel| pixel.to_be_bytes().into_iter().skip(1)).collect();
    let image = RgbImage::from_raw(w, h, rgb).ok_or(tr("this picture is broken"))?;
    let mut file = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut file, QUALITY);
    DynamicImage::from(image).write_with_encoder(encoder).map_err(|error| error.to_string())?;
    let data = BASE64_STANDARD.encode(file);
    Ok(PictureForModel { name: String::new(), w, h, kind: "image/jpeg".into(), data })
}

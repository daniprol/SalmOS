//! Turns the bytes of a file into pixels. This runs in a program of its own, so it may crash.

use std::io::Cursor;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::page::Page;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use os_core::{OpenedPicture, Picture, tr};

use super::MAX_SIDE;

/// Of a photo, in pixels. Even a very large panorama is below it.
const MAX_PHOTO_SIDE: u32 = 50_000;
/// What a photo may take while it is decoded: about 250 megapixels.
const MAX_PHOTO_BYTES: u64 = 1024 * 1024 * 1024;

/// The error is a sentence for the person.
pub fn decode(file: Vec<u8>, page: usize) -> Result<OpenedPicture, String> {
    if is_pdf(&file) { pdf(file, page) } else { photo(&file) }
}

/// Some programs write a few bytes before the actual start.
pub fn is_pdf(file: &[u8]) -> bool {
    let start = &file[..file.len().min(1024)];
    start.windows(5).any(|bytes| bytes == b"%PDF-")
}

fn photo(file: &[u8]) -> Result<OpenedPicture, String> {
    let (mut image, _) = opened(file)?;
    let (width, height) = (image.width(), image.height());
    if width.max(height) > MAX_SIDE {
        image = image.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    Ok(OpenedPicture { picture: picture(&image), page: 0, pages: 1, width, height })
}

/// A photo as it is, and whether its file loses a little of it to be small.
pub fn opened(file: &[u8]) -> Result<(DynamicImage, bool), String> {
    let in_words = |error: ImageError| match error {
        ImageError::Unsupported(_) => tr("SalmOS can't show this kind of file").to_string(),
        ImageError::Limits(_) => tr("this picture is too large").into(),
        _ => tr("this picture is broken").into(),
    };
    let reader = ImageReader::new(Cursor::new(file)).with_guessed_format();
    let mut reader = reader.map_err(|error| error.to_string())?;
    let is_jpeg = reader.format() == Some(ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_PHOTO_SIDE);
    limits.max_image_height = Some(MAX_PHOTO_SIDE);
    limits.max_alloc = Some(MAX_PHOTO_BYTES);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(in_words)?;
    // A phone that was held upright writes the picture lying on its side, and says so.
    let orientation = decoder.orientation().map_err(in_words)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(in_words)?;
    image.apply_orientation(orientation);
    Ok((image, is_jpeg))
}

pub fn picture(image: &DynamicImage) -> Picture {
    let pixels = image.to_rgba8().pixels().map(|pixel| on_white(pixel.0)).collect();
    Picture { w: image.width(), h: image.height(), pixels }
}

fn on_white([red, green, blue, alpha]: [u8; 4]) -> u32 {
    let alpha = u32::from(alpha);
    let mix = |color: u8| ((u32::from(color) * alpha + 255 * (255 - alpha)) / 255) as u8;
    u32::from_be_bytes([0, mix(red), mix(green), mix(blue)])
}

pub fn open_pdf(file: Vec<u8>) -> Result<Pdf, String> {
    Pdf::new(file).map_err(|error| match error {
        LoadPdfError::Decryption(_) => tr("this PDF needs a password").into(),
        _ => tr("this PDF is broken").into(),
    })
}

fn pdf(file: Vec<u8>, page: usize) -> Result<OpenedPicture, String> {
    let pdf = open_pdf(file)?;
    let pages = pdf.pages().len();
    let page = page.min(pages.saturating_sub(1));
    let sheet = pdf.pages().get(page).ok_or(tr("this PDF has no pages"))?;
    let (width, height) = sheet.render_dimensions();
    let (width, height) = (width.round() as u32, height.round() as u32);
    Ok(OpenedPicture { picture: draw_page(sheet, MAX_SIDE), page, pages, width, height })
}

/// A page on white paper, whose longest side has so many pixels.
pub fn draw_page(sheet: &Page<'_>, longest: u32) -> Picture {
    let (width, height) = sheet.render_dimensions();
    let scale = longest as f32 / width.max(height).max(1.0);
    let size = PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE };
    let (cache, settings) = (RenderCache::new(), InterpreterSettings::default());
    let drawn = hayro::render(sheet, &cache, &settings, &RenderSettings::default(), &size);
    let pixels = drawn.data().iter().map(|it| u32::from_be_bytes([0, it.r, it.g, it.b])).collect();
    Picture { w: drawn.width().into(), h: drawn.height().into(), pixels }
}

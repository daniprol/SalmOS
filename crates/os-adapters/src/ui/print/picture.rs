//! A picture of a document as a PDF has it.

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use krilla::image::Image;
use os_core::PictureInText;

/// From 1 to 100. Nobody sees a difference on paper.
const QUALITY: u8 = 88;

/// A photo loses a little again, like its file did, because it would be ten times larger otherwise. Drawings and letters
/// stay exact.
pub fn image_of(it: &PictureInText) -> Option<Image> {
    let picture = &it.picture;
    let (w, h) = (picture.w, picture.h);
    if w == 0 || h == 0 || picture.pixels.len() != w as usize * h as usize {
        return None;
    }
    let colors = picture.pixels.iter().map(|pixel| pixel.to_be_bytes());
    if it.is_photo {
        let rgb: Vec<u8> = colors.flat_map(|[_, r, g, b]| [r, g, b]).collect();
        let mut file = Vec::new();
        let encoder = JpegEncoder::new_with_quality(&mut file, QUALITY);
        encoder.write_image(&rgb, w, h, ExtendedColorType::Rgb8).ok()?;
        return Image::from_jpeg(file.into(), true).ok();
    }
    let rgba = colors.flat_map(|[_, r, g, b]| [r, g, b, 255]).collect();
    Some(Image::from_rgba8(rgba, w, h))
}

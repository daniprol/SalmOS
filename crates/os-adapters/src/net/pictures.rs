//! Large pictures on their way: each has a name, its size, and the bytes of a PNG or JPEG file. In the desktop, only the
//! name is left, see [`os_core::remote::PictureName`].

use std::collections::HashSet;
use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use aws_lc_rs::digest::{Context, SHA256};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder, ImageFormat, ImageReader, Limits};
use os_core::remote::PictureName;
use os_core::{NetPacket, OsError, Picture};
use tokio_tungstenite::tungstenite::Bytes;

use super::packing::PICTURE;

/// Larger ones aren't on any desktop, see `MAX_SIDE` in `crate::picture`.
const MAX_SIDE: u32 = 4096;
/// With so few colors, it is a drawing, and PNG is smaller and exact.
const COLORS_OF_A_DRAWING: usize = 256;
const JPEG_QUALITY: u8 = 85;
/// The name and the size are before the file.
const HEADER: usize = 16;

/// A picture for all viewers that need it.
pub(super) struct Shot {
    pub name: PictureName,
    picture: Arc<Picture>,
    packet: OnceLock<Option<Bytes>>,
}

impl Shot {
    pub fn new(picture: Arc<Picture>) -> Self {
        Shot { name: name_of(&picture), picture, packet: OnceLock::new() }
    }

    pub fn shows(&self, picture: &Arc<Picture>) -> bool {
        Arc::ptr_eq(&self.picture, picture) || self.picture == *picture
    }

    /// The packet with the picture. Making it takes some milliseconds, so it happens on a background thread and only
    /// once. `None` when there are more or fewer pixels than the size says.
    pub fn packet(&self) -> Option<Bytes> {
        self.packet.get_or_init(|| write(self.name, &self.picture)).clone()
    }
}

fn name_of(picture: &Picture) -> PictureName {
    let mut hash = Context::new(&SHA256);
    hash.update(&picture.w.to_le_bytes());
    let mut block = Vec::with_capacity(4096);
    for pixels in picture.pixels.chunks(1024) {
        block.clear();
        block.extend(pixels.iter().flat_map(|pixel| pixel.to_le_bytes()));
        hash.update(&block);
    }
    let hash = hash.finish();
    let number =
        |at| hash.as_ref()[at..].iter().take(4).fold(0, |sum, it| sum << 8 | u32::from(*it));
    PictureName([number(0), number(4)])
}

fn write(name: PictureName, picture: &Picture) -> Option<Bytes> {
    let (w, h) = (picture.w, picture.h);
    if picture.pixels.len() as u64 != u64::from(w) * u64::from(h) {
        return None;
    }
    let mut rgb = Vec::with_capacity(picture.pixels.len() * 3);
    for pixel in &picture.pixels {
        let [_, r, g, b] = pixel.to_be_bytes();
        rgb.extend([r, g, b]);
    }
    let mut bytes = vec![PICTURE];
    for number in [name.0[0], name.0[1], w, h] {
        bytes.extend(number.to_be_bytes());
    }
    let written = if is_drawing(&picture.pixels) {
        PngEncoder::new_with_quality(&mut bytes, CompressionType::Fast, FilterType::NoFilter)
            .write_image(&rgb, w, h, ExtendedColorType::Rgb8)
    } else {
        JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY).write_image(
            &rgb,
            w,
            h,
            ExtendedColorType::Rgb8,
        )
    };
    written.ok().map(|()| bytes.into())
}

fn is_drawing(pixels: &[u32]) -> bool {
    let mut colors = HashSet::new();
    pixels.chunk_by(|a, b| a == b).all(|run| {
        colors.insert(run[0]);
        colors.len() <= COLORS_OF_A_DRAWING
    })
}

/// The packet that arrives, without its first byte. The host can be anybody, so nothing in it is trusted.
pub(super) fn read(packet: &[u8]) -> Result<NetPacket, OsError> {
    let wrong = || OsError::Network("the host sent a picture that can't be read".into());
    let (header, file) = packet.split_at_checked(HEADER).ok_or_else(wrong)?;
    let (numbers, _) = header.as_chunks::<4>();
    let number = |at: usize| u32::from_be_bytes(numbers[at]);
    let (w, h) = (number(2), number(3));
    let format = image::guess_format(file).map_err(|_| wrong())?;
    if w.max(h) > MAX_SIDE || !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(wrong());
    }
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(w), Some(h));
    reader.limits(limits);
    let image = reader.decode().map_err(|_| wrong())?.into_rgb8();
    if image.dimensions() != (w, h) {
        return Err(wrong());
    }
    let pixels = image.pixels().map(|it| u32::from_be_bytes([0, it[0], it[1], it[2]])).collect();
    let name = PictureName([number(0), number(1)]);
    Ok(NetPacket::Picture { name, picture: Arc::new(Picture { w, h, pixels }) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(pixel: impl Fn(u32) -> u32) -> Arc<Picture> {
        Arc::new(Picture { w: 100, h: 60, pixels: (0..6000).map(pixel).collect() })
    }

    fn sent(picture: &Arc<Picture>) -> (Bytes, Arc<Picture>) {
        let shot = Shot::new(picture.clone());
        let packet = shot.packet().unwrap();
        let Ok(NetPacket::Picture { name, picture }) = read(&packet[1..]) else { panic!() };
        assert_eq!(name, shot.name);
        (packet, picture)
    }

    #[test]
    fn a_drawing_stays_exact_and_a_photo_nearly() {
        let drawing = picture(|n| if n % 7 == 0 { 0xff8800 } else { 0x102030 });
        let (packet, arrived) = sent(&drawing);
        assert_eq!((&packet[17..21], arrived), (&b"\x89PNG"[..], drawing));

        let photo = picture(|n| (n % 100) << 17 | (n / 100) << 9 | 0x40);
        let (packet, arrived) = sent(&photo);
        assert_eq!(packet[17..19], [0xff, 0xd8]);
        assert!(packet.len() < 6000);
        let channels = |it: &Picture| it.pixels.iter().flat_map(|it| it.to_be_bytes()).collect();
        let (before, after): (Vec<u8>, Vec<u8>) = (channels(&photo), channels(&arrived));
        assert!(before.iter().zip(&after).all(|(a, b)| a.abs_diff(*b) < 24));
    }

    #[test]
    fn different_pictures_have_different_names() {
        let one = Shot::new(picture(|n| n));
        assert!(one.shows(&picture(|n| n)));
        assert!(!one.shows(&picture(|n| n + 1)));
        assert_ne!(one.name, Shot::new(picture(|n| n + 1)).name);
        let wide = Picture { w: 60, h: 100, ..(*picture(|n| n)).clone() };
        assert_ne!(one.name, Shot::new(wide.into()).name);
    }

    #[test]
    fn a_picture_that_lies_about_itself_is_an_error() {
        let packet = Shot::new(picture(|n| n)).packet().unwrap();
        let with = |at: usize, byte: u8| {
            let mut wrong = packet[1..].to_vec();
            wrong[at] = byte;
            read(&wrong)
        };
        assert!(with(20, packet[21]).is_ok());
        for (at, byte) in [(11, 99), (11, 101), (8, 1), (16, 0)] {
            assert!(with(at, byte).is_err(), "{at}");
        }
        assert!(read(&packet[1..10]).is_err() && read(&packet[1..200]).is_err());
        let few = Arc::new(Picture { w: 100, h: 60, pixels: vec![1, 2] });
        assert_eq!(Shot::new(few).packet(), None);
    }
}

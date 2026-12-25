//! Pictures, and the files that are shown as one: photos, drawings and the pages of a PDF.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;

/// Turns a file into a picture. `page` counts from 0 and is only of use for documents. It takes a
/// while and the file can be broken, so it is called on a background thread.
pub type PictureReader = Arc<dyn Fn(&Path, usize) -> Result<OpenedPicture, OsError> + Send + Sync>;

/// Pixels as in [`crate::UiNode::BitmapBox`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Picture {
    pub w: u32,
    pub h: u32,
    #[serde(with = "pixels")]
    pub pixels: Vec<u32>,
}

/// A page of a file. The picture may be smaller than the file says.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OpenedPicture {
    pub picture: Picture,
    pub page: usize,
    /// 1 for everything that is not a document.
    pub pages: usize,
    /// The size in the file: pixels for a photo, points for a page of a PDF.
    pub width: u32,
    pub height: u32,
}

/// Pixels in JSON. A few are a list of numbers, which is easy to write. Many are one text with six
/// hexadecimal digits for each, because a list of a million numbers takes seconds.
pub(crate) mod pixels {
    use std::fmt;

    use serde::de::{Error, SeqAccess, Visitor};
    use serde::{Deserializer, Serialize, Serializer};

    const MOST_IN_A_LIST: usize = 4096;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";

    pub fn serialize<S: Serializer>(pixels: &Vec<u32>, serializer: S) -> Result<S::Ok, S::Error> {
        if pixels.len() <= MOST_IN_A_LIST {
            return pixels.serialize(serializer);
        }
        let mut text = String::with_capacity(pixels.len() * 6);
        for pixel in pixels {
            for shift in [20, 16, 12, 8, 4, 0] {
                text.push(DIGITS[(pixel >> shift) as usize & 15] as char);
            }
        }
        serializer.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u32>, D::Error> {
        deserializer.deserialize_any(Pixels)
    }

    struct Pixels;

    impl<'de> Visitor<'de> for Pixels {
        type Value = Vec<u32>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            write!(f, "a list of numbers, or a text with six hexadecimal digits for each pixel")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Vec<u32>, A::Error> {
            let mut pixels = Vec::new();
            while let Some(pixel) = list.next_element()? {
                pixels.push(pixel);
            }
            Ok(pixels)
        }

        fn visit_str<E: Error>(self, text: &str) -> Result<Vec<u32>, E> {
            let (groups, rest) = text.as_bytes().as_chunks::<6>();
            let pixel = |group: &[u8; 6]| {
                group
                    .iter()
                    .try_fold(0, |sum, digit| Some(sum << 4 | (*digit as char).to_digit(16)?))
            };
            let pixels = rest.is_empty().then(|| groups.iter().map(pixel).collect()).flatten();
            pixels.ok_or_else(|| E::custom("pixels need six hexadecimal digits each"))
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn many_pixels_become_one_text_and_come_back() {
        let small = Picture { w: 2, h: 1, pixels: vec![0, 0xff8800] };
        assert_eq!(json!(small)["pixels"], json!([0, 0xff8800]));
        let pixels: Vec<u32> = (0..5000).map(|n| n * 3000 % 0x1000000).collect();
        let large = Picture { w: 100, h: 50, pixels };
        let json = json!(large);
        assert!(json["pixels"].as_str().is_some_and(|text| text.starts_with("000000000bb8")));
        for picture in [small, large] {
            assert_eq!(serde_json::from_value::<Picture>(json!(picture)).unwrap(), picture);
        }
    }

    #[test]
    fn a_text_that_is_no_picture_is_an_error() {
        for pixels in ["ff88", "ff88zz", "é1234"] {
            let json = json!({ "w": 1, "h": 1, "pixels": pixels });
            assert!(serde_json::from_value::<Picture>(json).is_err(), "{pixels}");
        }
    }
}

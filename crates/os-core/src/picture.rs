//! Pictures, and the files that are shown as one: photos, drawings and the pages of a PDF.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;

/// Turns a file into a picture. `page` counts from 0 and is only of use for documents. It takes a
/// while and the file can be broken, so it is called on a background thread.
pub type PictureReader = Arc<dyn Fn(&Path, usize) -> Result<OpenedPicture, OsError> + Send + Sync>;

/// Pixels as in [`crate::UiNode::BitmapBox`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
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

/// A picture in a document, for the letter that stands for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureInText {
    pub letter: char,
    /// How large it is on the page, in pixels of which an inch has 96.
    pub w: u32,
    pub h: u32,
    /// Whether the file has a place of its own for it, so that no words are beside it here.
    #[serde(default)]
    pub is_alone: bool,
    /// Whether a printer can save it as a photo, which loses a little and is much smaller.
    #[serde(default)]
    pub is_photo: bool,
    #[serde(with = "shared")]
    pub picture: Arc<Picture>,
}

/// One picture for many who look at it.
mod shared {
    use std::sync::Arc;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::Picture;

    pub fn serialize<S: Serializer>(it: &Arc<Picture>, serializer: S) -> Result<S::Ok, S::Error> {
        it.as_ref().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(it: D) -> Result<Arc<Picture>, D::Error> {
        Picture::deserialize(it).map(Arc::new)
    }
}

/// Pixels in JSON. A few are a list of numbers, which is easy to write. Many are one text with six
/// hexadecimal digits for each, because a list of a million numbers takes seconds.
pub(crate) mod pixels {
    use std::fmt;

    use serde::de::{Error, SeqAccess, Visitor};
    use serde::ser::Error as _;
    use serde::{Deserializer, Serialize, Serializer};

    const MOST_IN_A_LIST: usize = 4096;
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    /// What each letter is worth as a digit. 255 is none.
    const VALUES: [u8; 256] = {
        let mut values = [255; 256];
        let mut value = 0;
        while value < 16 {
            values[DIGITS[value] as usize] = value as u8;
            values[DIGITS[value].to_ascii_uppercase() as usize] = value as u8;
            value += 1;
        }
        values
    };

    pub fn serialize<S: Serializer>(pixels: &Vec<u32>, serializer: S) -> Result<S::Ok, S::Error> {
        if pixels.len() <= MOST_IN_A_LIST {
            return pixels.serialize(serializer);
        }
        let mut text = Vec::with_capacity(pixels.len() * 6);
        for pixel in pixels {
            let digit = |shift: u32| DIGITS[(pixel >> shift) as usize & 15];
            text.extend([digit(20), digit(16), digit(12), digit(8), digit(4), digit(0)]);
        }
        serializer.serialize_str(&String::from_utf8(text).map_err(S::Error::custom)?)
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
            // A moving web page brings a million pixels many times a second, so this only looks each
            // digit up, and checks all of them together at the end.
            let mut wrong = 0;
            let mut digit = |digit: u8| {
                let value = VALUES[digit as usize];
                wrong |= value;
                u32::from(value)
            };
            let pixels = groups
                .iter()
                .map(|group| group.iter().fold(0, |sum, letter| sum << 4 | digit(*letter)));
            let pixels = pixels.collect();
            if wrong > 15 || !rest.is_empty() {
                return Err(E::custom("pixels need six hexadecimal digits each"));
            }
            Ok(pixels)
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

//! The form of a packet on the way. Both sides agree on it with HELLO and WELCOME, see [`os_core::remote::WIRE`]. Those
//! two and all of [`super::pairing`] are always plain text.
//!
//! - Text: a [`NetPacket`] as JSON, as every version understands it.
//! - Binary, beginning with [`ZIPPED`]: the same with `deflate`.
//! - Binary, beginning with [`PICTURE`]: a large picture, see [`super::pictures`].
//!
//! Every packet is zipped on its own. With one zip for the whole connection, the length of a packet would say if it
//! has the same words as an earlier one, and a guest who types could find out what somebody else has on the screen.

use std::io::Read;

use flate2::Compression;
use flate2::read::{DeflateDecoder, DeflateEncoder};
use os_core::{NetPacket, OsError};
use tokio_tungstenite::tungstenite::{Bytes, Utf8Bytes};

use super::pictures;

pub(super) const ZIPPED: u8 = 1;
pub(super) const PICTURE: u8 = 2;

/// A shorter text hardly gets smaller.
const LEAST: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Packet {
    Text(Utf8Bytes),
    Binary(Bytes),
}

impl Packet {
    pub fn len(&self) -> usize {
        match self {
            Packet::Text(text) => text.len(),
            Packet::Binary(bytes) => bytes.len(),
        }
    }
}

/// Zips a text if that makes it smaller.
pub(super) fn pack(text: String) -> Packet {
    if text.len() >= LEAST {
        let mut zipped = vec![ZIPPED];
        // Reading from memory never fails.
        let done =
            DeflateEncoder::new(text.as_bytes(), Compression::new(4)).read_to_end(&mut zipped);
        if done.is_ok() && zipped.len() < text.len() {
            return Packet::Binary(zipped.into());
        }
    }
    Packet::Text(text.into())
}

/// The text of a packet, which can be so long at most. `None` for anything else.
pub(super) fn text_of(packet: Packet, max: usize) -> Option<Utf8Bytes> {
    let bytes = match packet {
        Packet::Text(text) => return Some(text),
        Packet::Binary(bytes) => bytes,
    };
    let zipped = bytes.strip_prefix(&[ZIPPED])?;
    let mut text = String::new();
    // One byte more shows that there would be more.
    let unzipped = DeflateDecoder::new(zipped).take(max as u64 + 1).read_to_string(&mut text);
    (unzipped.is_ok() && text.len() <= max).then(|| text.into())
}

/// What a host said.
pub(super) fn read(packet: Packet, max: usize) -> Result<NetPacket, OsError> {
    if let Packet::Binary(bytes) = &packet
        && let Some(picture) = bytes.strip_prefix(&[PICTURE])
    {
        return pictures::read(picture);
    }
    let text = text_of(packet, max).ok_or(OsError::OtherVersion)?;
    // A newer SalmOS can say something that this one doesn't know.
    serde_json::from_str(&text).map_err(|_| OsError::OtherVersion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_get_smaller_and_come_back() {
        let long = "SalmOS ".repeat(1000);
        for text in ["short", &long, &"ñ".repeat(300)] {
            let packet = pack(text.into());
            assert_eq!(text_of(packet.clone(), 10_000).as_deref(), Some(text));
            assert_eq!(matches!(packet, Packet::Binary(_)), text.len() > 256);
        }
        assert!(pack(long).len() < 100);
    }

    #[test]
    fn a_packet_can_not_become_huge() {
        let bomb = pack("a".repeat(10_001));
        assert!(bomb.len() < 100);
        assert_eq!(text_of(bomb, 10_000), None);
        for wrong in [&[][..], &[ZIPPED, 7, 7, 7], &[9, 1]] {
            assert_eq!(text_of(Packet::Binary(wrong.to_vec().into()), 10_000), None);
        }
    }

    #[test]
    fn words_of_a_newer_version_are_an_error_with_a_name() {
        let known = serde_json::to_string(&NetPacket::Got { version: 7 }).unwrap();
        assert_eq!(read(pack(known), 1000).unwrap(), NetPacket::Got { version: 7 });
        let future = pack(r#"{ "packet": "FROM_THE_FUTURE" }"#.into());
        assert_eq!(read(future, 1000).unwrap_err(), OsError::OtherVersion);
    }
}

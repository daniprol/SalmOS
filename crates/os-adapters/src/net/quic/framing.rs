//! Where a packet in a QUIC stream ends. A text is one line: `serde_json` adds no line breaks, and writes those in a
//! text as `\n`. Anything else begins with a zero byte, which no line does, and its length in four bytes.

use std::io::{Error, ErrorKind};

use tokio_util::bytes::{Buf, BufMut, BytesMut};
use tokio_util::codec::{Decoder, Encoder, LinesCodec, LinesCodecError};

use super::Packet;

const BINARY: u8 = 0;
const HEADER: usize = 5;

#[derive(Clone)]
pub(super) struct Framing {
    lines: LinesCodec,
    max: usize,
}

impl Framing {
    /// Longer packets are an error.
    pub fn new(max: usize) -> Self {
        Framing { lines: LinesCodec::new_with_max_length(max), max }
    }
}

impl Decoder for Framing {
    type Item = Packet;
    type Error = LinesCodecError;

    fn decode(&mut self, bytes: &mut BytesMut) -> Result<Option<Packet>, LinesCodecError> {
        if bytes.first() != Some(&BINARY) {
            return Ok(self.lines.decode(bytes)?.map(|line| Packet::Text(line.into())));
        }
        let Some(length) = bytes.get(1..HEADER).and_then(|length| length.first_chunk()) else {
            return Ok(None);
        };
        let length = u32::from_be_bytes(*length) as usize;
        if length > self.max {
            return Err(LinesCodecError::MaxLineLengthExceeded);
        }
        if bytes.len() < HEADER + length {
            return Ok(None);
        }
        bytes.advance(HEADER);
        Ok(Some(Packet::Binary(bytes.split_to(length).freeze())))
    }

    fn decode_eof(&mut self, bytes: &mut BytesMut) -> Result<Option<Packet>, LinesCodecError> {
        if bytes.first() != Some(&BINARY) {
            return Ok(self.lines.decode_eof(bytes)?.map(|line| Packet::Text(line.into())));
        }
        self.decode(bytes)?.map(Some).ok_or_else(|| Error::from(ErrorKind::UnexpectedEof).into())
    }
}

impl Encoder<Packet> for Framing {
    type Error = LinesCodecError;

    fn encode(&mut self, packet: Packet, bytes: &mut BytesMut) -> Result<(), LinesCodecError> {
        match packet {
            Packet::Text(text) => self.lines.encode(text, bytes),
            Packet::Binary(body) => {
                let length = u32::try_from(body.len())
                    .map_err(|_| LinesCodecError::MaxLineLengthExceeded)?;
                bytes.reserve(HEADER + body.len());
                bytes.put_u8(BINARY);
                bytes.put_u32(length);
                bytes.put(body);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_of_both_kinds_arrive_in_pieces() {
        let packets = [
            Packet::Text(r#"{"a":"\n"}"#.into()),
            Packet::Binary(b"\0\n\0ab\n".to_vec().into()),
            Packet::Binary(Vec::new().into()),
            Packet::Text("ñ".into()),
        ];
        let mut framing = Framing::new(100);
        let mut stream = BytesMut::new();
        packets.iter().for_each(|it| framing.encode(it.clone(), &mut stream).unwrap());
        let (mut arrived, mut buffer) = (Vec::new(), BytesMut::new());
        for byte in stream {
            buffer.put_u8(byte);
            arrived.extend(framing.decode(&mut buffer).unwrap());
        }
        assert_eq!(arrived, packets);
        assert!(framing.decode_eof(&mut buffer).unwrap().is_none());
    }

    #[test]
    fn a_packet_that_is_too_long_or_cut_off_is_an_error() {
        let mut framing = Framing::new(100);
        let mut long = BytesMut::from(&[0, 0, 0, 0, 101][..]);
        assert!(framing.decode(&mut long).is_err());
        let mut cut = BytesMut::from(&[0, 0, 0, 0, 9, 1][..]);
        assert!(framing.decode(&mut cut).unwrap().is_none());
        assert!(framing.decode_eof(&mut cut).is_err());
    }
}

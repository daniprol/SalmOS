//! The two drawn faces of `assets/fonts.json`, thin and chunky. The five pixel faces that the
//! rest of the UI uses are those two with different spacing.

use std::sync::OnceLock;

use serde::Deserialize;

use super::Face;

const FIRST: usize = 0x20;
const COUNT: usize = 224;
const SPACE: i32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    /// One byte per pixel row, top row first. The high bit is the leftmost pixel.
    pub rows: [u8; 8],
    /// The first column to draw.
    pub left: i32,
    /// How far the next letter is.
    pub advance: i32,
}

const NOTHING: Glyph = Glyph { rows: [0; 8], left: 0, advance: 0 };
const UNKNOWN: [u8; 8] = [0x7c, 0x44, 0x44, 0x44, 0x44, 0x44, 0x7c, 0];

/// Symbols outside Latin-1 that language models like to use.
const EXTRAS: [(char, [u8; 8]); 9] = [
    ('…', [0, 0, 0, 0, 0, 0, 0xa8, 0]),
    ('•', [0, 0, 0x30, 0x78, 0x78, 0x30, 0, 0]),
    ('→', [0, 0x10, 0x18, 0xfc, 0x18, 0x10, 0, 0]),
    ('←', [0, 0x20, 0x60, 0xfc, 0x60, 0x20, 0, 0]),
    ('↑', [0x10, 0x38, 0x7c, 0x10, 0x10, 0x10, 0x10, 0]),
    ('↓', [0x10, 0x10, 0x10, 0x10, 0x7c, 0x38, 0x10, 0]),
    ('✓', [0, 0x04, 0x04, 0x08, 0x48, 0x30, 0x10, 0]),
    ('✗', [0, 0x44, 0x28, 0x10, 0x28, 0x44, 0, 0]),
    ('█', [0xfc; 8]),
];

/// The spaced glyphs of the pixel faces, in the order of [`Face`].
fn glyph_tables() -> &'static [Vec<Glyph>; 5] {
    #[derive(Deserialize)]
    struct FontFile {
        faces: Faces,
    }
    #[derive(Deserialize)]
    struct Faces {
        thin: String,
        chunky: String,
    }
    static TABLES: OnceLock<[Vec<Glyph>; 5]> = OnceLock::new();
    TABLES.get_or_init(|| {
        let file: FontFile = serde_json::from_str(include_str!("../assets/fonts.json"))
            .expect("fonts.json is built in");
        [Face::Thin, Face::Strong, Face::Chunky, Face::Cell, Face::Mono].map(|face| {
            let hex = match face {
                Face::Chunky | Face::Cell => &file.faces.chunky,
                _ => &file.faces.thin,
            };
            (0..COUNT).map(|index| space_out(face, decode(hex, index))).collect()
        })
    })
}

fn decode(hex: &str, index: usize) -> [u8; 8] {
    std::array::from_fn(|row| {
        let at = index * 16 + row * 2;
        hex.get(at..at + 2).and_then(|byte| u8::from_str_radix(byte, 16).ok()).unwrap_or(0)
    })
}

/// Fixed cells for `Cell` and `Mono`. The others are as wide as their ink plus one pixel.
fn space_out(face: Face, rows: [u8; 8]) -> Glyph {
    let ink = rows.iter().fold(0, |all, row| all | row);
    match face {
        Face::Cell => Glyph { rows, left: 0, advance: 8 },
        Face::Mono => Glyph { rows, left: 0, advance: 6 },
        _ if ink == 0 => Glyph { rows, left: 0, advance: SPACE },
        _ => {
            let (left, right) = (ink.leading_zeros() as i32, 7 - ink.trailing_zeros() as i32);
            let gap = if face == Face::Strong { 3 } else { 2 };
            Glyph { rows, left, advance: right - left + gap }
        }
    }
}

/// How to draw a character in one of the pixel faces. Characters that the fonts lack become an
/// empty box.
pub fn glyph(face: Face, ch: char) -> Glyph {
    // The outline faces come after the pixel faces and have no table here.
    let table = glyph_tables().get(face as usize).unwrap_or(&glyph_tables()[0]);
    let ch = match ch {
        '\n' => ' ',
        '\t' => return Glyph { advance: table[0].advance * 4, ..NOTHING },
        _ if super::is_invisible(ch) => return NOTHING,
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        '‐'..='―' | '−' => '-',
        '│' => '|',
        '─' => '-',
        other => other,
    };
    if let Some(found) = (ch as usize).checked_sub(FIRST).and_then(|index| table.get(index)) {
        return *found;
    }
    let extra = EXTRAS.iter().find(|(symbol, _)| *symbol == ch);
    space_out(face, extra.map_or(UNKNOWN, |(_, rows)| *rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_characters_get_a_box_and_typographic_ones_a_lookalike() {
        assert_eq!(glyph(Face::Thin, '鮭').rows, UNKNOWN);
        assert_eq!(glyph(Face::Thin, '“'), glyph(Face::Thin, '"'));
        assert_ne!(glyph(Face::Thin, '…').rows, UNKNOWN);
    }
}

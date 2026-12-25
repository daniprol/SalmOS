//! Pixel fonts: glyphs, text width, line wrapping and shortening.
//!
//! There are two drawn faces in `assets/fonts.json`, thin and chunky. The five faces that the
//! rest of the UI uses are those two with different spacing.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::OnceLock;

use os_core::theme::Font;
use serde::Deserialize;

/// Height of one line of text.
pub const LINE: i32 = 11;
/// Height of the letters themselves.
pub const LETTER: i32 = 8;

const FIRST: usize = 0x20;
const COUNT: usize = 224;
const SPACE: i32 = 4;

/// The four fonts a theme can choose, and `Mono` for terminal output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Thin,
    /// Thin, drawn twice, one pixel apart.
    Strong,
    Chunky,
    /// Chunky in cells of 8 pixels.
    Cell,
    /// Thin in cells of 6 pixels.
    Mono,
}

impl From<Font> for Face {
    fn from(font: Font) -> Self {
        match font {
            Font::Thin | Font::Sans => Face::Thin,
            Font::Strong | Font::SansBold => Face::Strong,
            Font::Chunky => Face::Chunky,
            Font::Cell => Face::Cell,
            Font::SansMono => Face::Mono,
        }
    }
}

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

/// The spaced glyphs of all five faces, in the order of [`Face`].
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
        let file: FontFile = serde_json::from_str(include_str!("assets/fonts.json"))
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

/// How to draw a character. Characters that the fonts lack become an empty box.
pub fn glyph(face: Face, ch: char) -> Glyph {
    let table = &glyph_tables()[face as usize];
    let ch = match ch {
        '\n' => ' ',
        '\t' => return Glyph { advance: table[0].advance * 4, ..NOTHING },
        '\0'..='\u{1f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}' => return NOTHING,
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

pub fn text_width(face: Face, text: &str) -> i32 {
    text.chars().map(|ch| glyph(face, ch).advance).sum()
}

/// Splits text into lines that fit in `width`, as byte ranges of `text`. Lines break at spaces.
/// A word that is too long for a line is cut.
pub fn wrap(face: Face, text: &str, width: i32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut word_start = 0;
    for paragraph in text.split('\n') {
        let mut line = word_start..word_start;
        for word in paragraph.split(' ') {
            let word_end = word_start + word.len();
            let reach = |start: usize| start + cut_point(face, &text[start..word_end], width);
            if !line.is_empty() && reach(line.start) < word_end {
                lines.push(line);
                line = word_start..word_start;
            }
            while reach(line.start) < word_end {
                let cut = reach(line.start);
                lines.push(line.start..cut);
                line.start = cut;
            }
            line.end = word_end;
            word_start = word_end + 1;
        }
        lines.push(line);
    }
    lines
}

/// The byte length of the longest start of `text` that fits in `width`. At least one character,
/// so that wrapping always moves on.
fn cut_point(face: Face, text: &str, width: i32) -> usize {
    let mut used = 0;
    for (at, ch) in text.char_indices() {
        used += glyph(face, ch).advance;
        if used > width && at > 0 {
            return at;
        }
    }
    text.len()
}

/// The text, shortened with "…" when it does not fit in `width`.
pub fn shorten(face: Face, text: &str, width: i32) -> Cow<'_, str> {
    if text_width(face, text) <= width {
        return Cow::Borrowed(text);
    }
    let room = width - glyph(face, '…').advance;
    let first = text.chars().next().map_or(0, |ch| glyph(face, ch).advance);
    if room < first {
        return Cow::Borrowed("");
    }
    Cow::Owned(format!("{}…", text[..cut_point(face, text, room)].trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(text: &str, width: i32) -> Vec<&str> {
        wrap(Face::Mono, text, width).into_iter().map(|line| &text[line]).collect()
    }

    #[test]
    fn letters_are_spaced_by_their_ink() {
        assert_eq!(text_width(Face::Thin, "il"), 8);
        assert_eq!(text_width(Face::Thin, "a b"), 6 + 4 + 6);
        assert_eq!(text_width(Face::Strong, "a"), 7);
        assert_eq!(text_width(Face::Cell, "il"), 16);
        assert_eq!(text_width(Face::Mono, "il"), 12);
    }

    #[test]
    fn lines_break_at_spaces() {
        assert_eq!(wrapped("one two three", 7 * 6), ["one two", "three"]);
        assert_eq!(wrapped("a\n\nb", 60), ["a", "", "b"]);
        assert_eq!(wrapped("  indented", 60), ["  indented"]);
        assert_eq!(wrapped("", 60), [""]);
    }

    #[test]
    fn long_words_are_cut() {
        assert_eq!(wrapped("go abcdefgh", 3 * 6), ["go", "abc", "def", "gh"]);
        assert_eq!(wrapped("añé", 0), ["a", "ñ", "é"]);
    }

    #[test]
    fn long_text_is_shortened_to_the_width() {
        assert_eq!(shorten(Face::Mono, "short", 30), "short");
        assert_eq!(shorten(Face::Mono, "shorter", 30), "shor…");
        assert_eq!(shorten(Face::Mono, "shorter", 3), "");
    }

    #[test]
    fn unknown_characters_get_a_box_and_typographic_ones_a_lookalike() {
        assert_eq!(glyph(Face::Thin, '鮭').rows, UNKNOWN);
        assert_eq!(glyph(Face::Thin, '“'), glyph(Face::Thin, '"'));
        assert_ne!(glyph(Face::Thin, '…').rows, UNKNOWN);
    }
}

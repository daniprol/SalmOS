//! Fonts: text width, line wrapping and shortening.
//!
//! Pixel themes use the drawn faces in [`pixel`], Smooth themes the outline faces in [`outline`].

pub mod outline;
pub mod pixel;

use std::borrow::Cow;
use std::ops::Range;

use os_core::theme::Font;

/// Height of the letters, from the top of a capital to one pixel below the baseline.
pub const LETTER: i32 = 8;
/// Where the baseline is, counted from the top of the letters.
pub const BASELINE: i32 = 7;

/// The fonts a theme can choose, and `Mono` for terminal output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Thin,
    /// Thin, drawn twice, one pixel apart.
    Strong,
    Chunky,
    /// Chunky in cells of 8 pixels.
    Cell,
    /// Thin in cells of 6 pixels.
    Mono,
    Sans,
    SansBold,
    SansMono,
}

impl From<Font> for Face {
    fn from(font: Font) -> Self {
        match font {
            Font::Thin => Face::Thin,
            Font::Strong => Face::Strong,
            Font::Chunky => Face::Chunky,
            Font::Cell => Face::Cell,
            Font::Sans => Face::Sans,
            Font::SansBold => Face::SansBold,
            Font::SansMono => Face::SansMono,
        }
    }
}

impl Face {
    /// True for the outline faces, whose letters do not start at whole pixels.
    pub fn is_outline(self) -> bool {
        matches!(self, Face::Sans | Face::SansBold | Face::SansMono)
    }
}

/// Characters that take no space.
fn is_invisible(ch: char) -> bool {
    ch != '\n'
        && ch != '\t'
        && matches!(ch, '\0'..='\u{1f}' | '\u{200b}'..='\u{200f}' | '\u{fe00}'..='\u{fe0f}')
}

/// How far the next letter is.
pub fn advance(face: Face, ch: char) -> f32 {
    if face.is_outline() {
        outline::advance(face, ch)
    } else {
        pixel::glyph(face, ch).advance as f32
    }
}

/// The exact length of a text: where a letter after it would start.
pub fn text_length(face: Face, text: &str) -> f32 {
    text.chars().map(|ch| advance(face, ch)).sum()
}

/// The whole pixels that a text needs.
pub fn text_width(face: Face, text: &str) -> i32 {
    whole_pixels(face, text_length(face, text))
}

/// Outline letters can reach a little beyond their length.
fn whole_pixels(face: Face, length: f32) -> i32 {
    length.ceil() as i32 + i32::from(face.is_outline())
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
    let mut used = 0.0;
    for (at, ch) in text.char_indices() {
        used += advance(face, ch);
        if whole_pixels(face, used) > width && at > 0 {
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
    let room = width - text_width(face, "…");
    let first = text.chars().next().map_or(0.0, |ch| advance(face, ch));
    if (room as f32) < first {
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
    fn outline_text_is_as_long_as_the_advances_in_the_table() {
        let mille = |parts: &[u32]| parts.iter().sum::<u32>() as f32 * outline::size() / 1000.0;
        assert!((text_length(Face::Sans, "Hi") - mille(&[743, 242])).abs() < 1e-4);
        assert!((text_length(Face::SansMono, "Hi, ñ…") - mille(&[600; 6])).abs() < 1e-4);
        let sum: f32 = "Salmon é".chars().map(|ch| advance(Face::SansBold, ch)).sum();
        assert_eq!(text_width(Face::SansBold, "Salmon é"), sum.ceil() as i32 + 1);
    }

    #[test]
    fn outline_text_wraps_and_is_shortened_like_the_rest() {
        let text = "Bread for Saturday and a surprisinglylongword";
        for line in wrap(Face::Sans, text, 60) {
            assert!(text_width(Face::Sans, &text[line]) <= 60);
        }
        let short = shorten(Face::Sans, text, 60);
        assert!(short.ends_with('…') && text_width(Face::Sans, &short) <= 60);
    }
}

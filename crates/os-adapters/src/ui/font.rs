//! Where texts break and which letter is where. How wide a letter is comes from `os-look`.

use std::ops::Range;

pub use os_look::text::Font;
use os_look::text::{measure, shape};

/// How long a text is.
pub fn text_length(font: Font, text: &str) -> f32 {
    measure(text, font)
}

/// The whole pixels that a text needs.
pub fn text_width(font: Font, text: &str) -> i32 {
    measure(text, font).ceil() as i32
}

/// Splits text into lines that fit in `width`, as byte ranges of `text`. Lines break at spaces.
/// A word that is too long for a line is cut.
pub fn wrap(font: Font, text: &str, width: i32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut first = 0;
    for paragraph in text.split('\n') {
        wrap_paragraph(font, paragraph, width as f32, |line| {
            lines.push(first + line.start..first + line.end);
        });
        first += paragraph.len() + 1;
    }
    lines
}

fn wrap_paragraph(font: Font, text: &str, width: f32, mut add: impl FnMut(Range<usize>)) {
    let letters = shape(text, font);
    let fits = |from: usize, to: usize| letters.x_at(to) - letters.x_at(from) <= width;
    let mut line = 0..0;
    let mut word_start = 0;
    for word in text.split(' ') {
        let word_end = word_start + word.len();
        if !line.is_empty() && !fits(line.start, word_end) {
            add(line);
            line = word_start..word_start;
        }
        while !fits(line.start, word_end) {
            let ends = text[line.start..word_end].char_indices().skip(1).map(|(at, _)| at);
            let cuts = ends.map(|at| line.start + at);
            // At least one letter, so that wrapping always moves on.
            let least = letters.letter_end(line.start).filter(|end| *end < word_end);
            let Some(least) = least else { break };
            let cut = cuts.take_while(|cut| fits(line.start, *cut)).last().unwrap_or(least);
            add(line.start..cut);
            line.start = cut;
        }
        line.end = word_end;
        word_start = word_end + 1;
    }
    add(line);
}

/// The byte of the letter that starts closest to `x`, or the end of the text.
pub fn closest_letter(font: Font, text: &str, x: f32) -> usize {
    let letters = shape(text, font);
    let ends = text.char_indices().map(|(at, letter)| (at, at + letter.len_utf8()));
    let middle = |(start, end): (usize, usize)| (letters.x_at(start) + letters.x_at(end)) / 2.0;
    ends.into_iter().find(|letter| x < middle(*letter)).map_or(text.len(), |(start, _)| start)
}

#[cfg(test)]
mod tests {
    use os_look::text::{Face, font, shorten};

    use super::*;

    const MONO: Font = font(Face::JetBrains, 10.0);

    fn wrapped(text: &str, letters: i32) -> Vec<&str> {
        let width = (measure("m", MONO) * letters as f32).ceil() as i32;
        wrap(MONO, text, width).into_iter().map(|line| &text[line]).collect()
    }

    #[test]
    fn lines_break_at_spaces() {
        assert_eq!(wrapped("one two three", 7), ["one two", "three"]);
        assert_eq!(wrapped("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(wrapped("  indented", 10), ["  indented"]);
        assert_eq!(wrapped("", 10), [""]);
    }

    #[test]
    fn long_words_are_cut() {
        assert_eq!(wrapped("go abcdefgh", 3), ["go", "abc", "def", "gh"]);
        assert_eq!(wrapped("añé", 0), ["a", "ñ", "é"]);
        assert_eq!(wrapped("👩\u{200d}💻👋🏽", 0), ["👩\u{200d}💻", "👋🏽"]);
    }

    #[test]
    fn wrapped_and_shortened_text_fits() {
        let font = font(Face::Geist, 13.5);
        let text = "Bread for Saturday and a surprisinglylongword";
        for line in wrap(font, text, 90) {
            assert!(text_width(font, &text[line]) <= 91);
        }
        assert!(text_width(font, &shorten(text, font, 90.0)) <= 90);
    }

    #[test]
    fn the_closest_letter_is_found() {
        let half = measure("m", MONO) / 2.0;
        assert_eq!(closest_letter(MONO, "añb", half * 0.9), 0);
        assert_eq!(closest_letter(MONO, "añb", half * 1.1), 1);
        assert_eq!(closest_letter(MONO, "añb", half * 3.1), "añ".len());
        assert_eq!(closest_letter(MONO, "añb", 999.0), "añb".len());
    }
}

//! Makes the glyphs of a line. Each font draws the letters that it has, and leaves the others to the next one.

use std::ops::Range;

use harfrust::{Buffer, Direction, Language, Script, ShapeOptions, ShaperFont, unicode};

use super::pieces::{Piece, pieces};
use super::scripts::{Wanted, language_of, script_of};
use super::{Face, Font, Fonts, Glyph, Run, Source};

/// Fonts that help out when a letter is missing. After them come those that are installed.
const STAND_INS: [Face; 3] = [Face::Vera, Face::Inter, Face::JetBrains];
/// How far up or down a font can move an accent, as a part of the size. Hundreds of them on one letter would
/// cover the lines above it.
const MOST_UP: f32 = 0.5;

/// A line on its way to a [`Run`].
struct Line<'a> {
    text: &'a str,
    font: Font,
    /// With kana in it, the Chinese characters of a line are Japanese.
    has_kana: bool,
    run: Run,
}

/// A glyph from HarfRust.
struct Shaped {
    id: u32,
    byte: usize,
    x: f32,
    up: f32,
    advance: f32,
}

/// A part of the text for one installed font, or for none.
struct Part {
    range: Range<usize>,
    source: Option<Source>,
    wanted: Wanted,
}

impl Fonts {
    pub(super) fn line(&mut self, text: &str, font: Font) -> Run {
        let has_kana = text.contains(|letter| matches!(letter, '\u{3041}'..='\u{30ff}'));
        let mut line = Line { text, font, has_kana, run: Run::default() };
        for piece in pieces(text) {
            let built_in = [font.face].into_iter().chain(STAND_INS).map(Source::BuiltIn);
            let chain: Vec<_> = self.emoji(&line, &piece).into_iter().chain(built_in).collect();
            self.add(&mut line, &piece, &chain);
        }
        line.finish()
    }

    /// The font with the pictures of a piece.
    fn emoji(&mut self, line: &Line, piece: &Piece) -> Option<Source> {
        let mut letters = line.text[piece.range.clone()].chars().filter(|_| piece.is_emoji);
        letters.find_map(|letter| self.find(Wanted::Emoji, letter))
    }

    /// Adds a piece with the first font of a chain. What it doesn't have is left to the others.
    fn add(&mut self, line: &mut Line, piece: &Piece, chain: &[Source]) {
        let Some((first, others)) = chain.split_first() else {
            return self.add_installed(line, piece);
        };
        let glyphs = self.glyphs(line, piece, *first, None);
        let letters: Vec<_> = glyphs.chunk_by(|a, b| a.byte == b.byte).collect();
        let is_known = |letter: &&[Shaped]| letter.iter().all(|glyph| glyph.id != 0);
        // All letters that are missing together go to the next font together.
        let mut end = 0;
        for same in letters.chunk_by(|a, b| is_known(a) == is_known(b)) {
            let start = end;
            end += same.len();
            if is_known(&same[0]) {
                same.iter().for_each(|letter| line.push(*first, letter));
                continue;
            }
            // The letter after them in the text is on their left in text from right to left.
            let (from, next) = if piece.is_rtl {
                (end - 1, start.checked_sub(1).and_then(|before| letters.get(before)))
            } else {
                (start, letters.get(end))
            };
            let range = letters[from][0].byte..next.map_or(piece.range.end, |next| next[0].byte);
            self.add(line, &Piece { range, ..piece.clone() }, others);
        }
    }

    /// Adds letters that no built-in font has. Those that nobody has become boxes.
    fn add_installed(&mut self, line: &mut Line, piece: &Piece) {
        let mut parts = self.parts(line, piece);
        if piece.is_rtl {
            parts.reverse();
        }
        for Part { range, source, wanted } in parts {
            let source = source.unwrap_or(Source::BuiltIn(STAND_INS[2]));
            let glyphs = self.glyphs(line, &Piece { range, ..piece.clone() }, source, Some(wanted));
            for letter in glyphs.chunk_by(|a, b| a.byte == b.byte) {
                line.push(source, letter);
            }
        }
    }

    fn parts(&mut self, line: &Line, piece: &Piece) -> Vec<Part> {
        let text = &line.text[piece.range.clone()];
        // Signs go with the letters before them, and at the start with those after them.
        let mut script = text.chars().find_map(|letter| line.script(letter));
        let mut parts: Vec<Part> = Vec::new();
        for (at, letter) in text.char_indices() {
            script = line.script(letter).or(script);
            let start = piece.range.start + at;
            let end = start + letter.len_utf8();
            let own = unicode::script(letter as u32);
            let wanted = match own {
                Script::UNKNOWN => Wanted::Letters(own),
                _ => Wanted::Letters(script.unwrap_or(Script::COMMON)),
            };
            let last = parts.last_mut();
            if own == Script::INHERITED
                && let Some(last) = last
            {
                last.range.end = end;
                continue;
            }
            let source = self.find(wanted, letter);
            match last {
                Some(last) if (last.source, last.wanted) == (source, wanted) => {
                    last.range.end = end
                }
                _ => parts.push(Part { range: start..end, source, wanted }),
            }
        }
        parts
    }

    /// An installed font with a letter, once it was really read.
    fn find(&mut self, wanted: Wanted, letter: char) -> Option<Source> {
        loop {
            let number = self.installed.find(wanted, letter)?;
            if self.load(Source::Installed(number)).is_some() {
                return Some(Source::Installed(number));
            }
            self.installed.forget(number);
        }
    }

    /// The glyphs of a piece in one font, from left to right.
    fn glyphs(
        &mut self,
        line: &Line,
        piece: &Piece,
        source: Source,
        wanted: Option<Wanted>,
    ) -> Vec<Shaped> {
        let Some(loaded) = self.load(source) else { return Vec::new() };
        let scale = line.font.size / loaded.units;
        let most_up = line.font.size * MOST_UP;
        let mut letters = Buffer::new();
        letters.push_str(&line.text[piece.range.clone()]);
        letters.set_direction(if piece.is_rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        });
        letters.set_language(wanted.and_then(language_of).and_then(Language::new));
        letters.guess_segment_properties();
        let shaper = ShaperFont::new(&loaded.shaper);
        if harfrust::shape(&shaper, &mut letters, ShapeOptions::default()).is_err() {
            return Vec::new();
        }
        let glyphs = letters.glyph_infos().iter().zip(letters.glyph_positions());
        glyphs
            .map(|(info, place)| Shaped {
                id: info.glyph_id,
                byte: piece.range.start + info.cluster as usize,
                x: place.x_offset as f32 * scale,
                up: (place.y_offset as f32 * scale).clamp(-most_up, most_up),
                advance: place.x_advance as f32 * scale + line.font.track,
            })
            .collect()
    }
}

impl Line<'_> {
    /// The script to look for a font with.
    fn script(&self, letter: char) -> Option<Script> {
        match script_of(letter)? {
            Script::KATAKANA => Some(Script::HIRAGANA),
            Script::HAN if self.has_kana => Some(Script::HIRAGANA),
            script => Some(script),
        }
    }

    /// Adds the glyphs of one letter. An accent that is missing is no reason to spoil it with a box.
    fn push(&mut self, source: Source, letter: &[Shaped]) {
        let is_missing = letter.iter().all(|glyph| glyph.id == 0);
        for glyph in letter.iter().filter(|glyph| is_missing || glyph.id != 0) {
            let Run { glyphs, width, starts } = &mut self.run;
            glyphs.push(Glyph {
                source,
                id: glyph.id,
                x: *width + glyph.x,
                up: glyph.up,
                byte: glyph.byte,
            });
            // How wide it is for now, and where it starts in the end.
            starts.push((glyph.byte, glyph.advance));
            *width += glyph.advance;
        }
    }

    fn finish(self) -> Run {
        let mut run = self.run;
        run.starts.sort_by_key(|(byte, _)| *byte);
        let mut x = 0.0;
        for (_, start) in &mut run.starts {
            (*start, x) = (x, x + *start);
        }
        run
    }
}

// Tests have no installed fonts, so letters that are not built in are boxes here.
#[cfg(test)]
mod tests {
    use crate::text::{Face, font, shape};

    fn bytes(text: &str) -> Vec<usize> {
        shape(text, font(Face::Geist, 13.5)).glyphs.iter().map(|glyph| glyph.byte).collect()
    }

    #[test]
    fn every_letter_is_drawn_once() {
        for text in [
            "Re: שלום world → 中文 ok",
            "שלום SalmOS 24, abc שלום",
            "a👋b 🎉 ש👋ש",
            "\u{202e}abc中",
        ] {
            let mut seen = bytes(text);
            seen.sort_unstable();
            seen.retain(|byte| !text[*byte..].starts_with('\u{202e}'));
            let letters = text.char_indices().filter(|(_, letter)| *letter != '\u{202e}');
            assert_eq!(seen, letters.map(|(at, _)| at).collect::<Vec<_>>(), "{text}");
        }
    }

    #[test]
    fn hebrew_goes_to_the_left_and_the_words_around_it_do_not() {
        assert_eq!(bytes("a שלם b"), [0, 1, 6, 4, 2, 8, 9]);
        assert_eq!(bytes("שa中 ב"), [7, 6, 2, 3, 0]);
    }

    #[test]
    fn an_accent_that_is_missing_adds_no_box() {
        let run = shape("a\u{1ab0}b", font(Face::Geist, 13.5));
        assert!(run.glyphs.iter().all(|glyph| glyph.id != 0), "{run:?}");
        assert_eq!(run.x_at(1), run.x_at("a\u{1ab0}".len()));
    }
}

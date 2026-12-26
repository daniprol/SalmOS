//! Cuts a line into the pieces that are shaped on their own: text from left to right, text from right to
//! left, and emoji.

use std::ops::Range;

use unicode_bidi::{BidiClass, ParagraphBidiInfo, bidi_class};

use super::scripts::script_of;

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub range: Range<usize>,
    pub is_rtl: bool,
    pub is_emoji: bool,
}

/// The pieces of a line in the order in which they are seen, from the left.
pub fn pieces(text: &str) -> Vec<Piece> {
    if !text.chars().any(turns_text) {
        return cut(text, 0..text.len(), false);
    }
    let order = ParagraphBidiInfo::new(text, None);
    let (levels, runs) = order.visual_runs(0..text.len());
    let mut pieces = Vec::new();
    for run in runs {
        let is_rtl = levels[run.start].is_rtl();
        let mut parts = cut(text, run, is_rtl);
        if is_rtl {
            parts.reverse();
        }
        pieces.append(&mut parts);
    }
    pieces
}

/// If a letter goes from right to left, or is a sign that changes the direction.
fn turns_text(letter: char) -> bool {
    use BidiClass::{AL, AN, LRE, LRO, R, RLE, RLI, RLO};
    // Everything before Hebrew goes from left to right.
    letter >= '\u{590}' && matches!(bidi_class(letter), R | AL | AN | RLE | RLO | RLI | LRE | LRO)
}

/// Cuts a part with one direction, in the order of the text. A sequence that is one picture stays together.
fn cut(text: &str, part: Range<usize>, is_rtl: bool) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let (mut script, mut is_joined) = (None, false);
    let mut letters = text[part.clone()].char_indices().peekable();
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let start = part.start + at;
        let end = start + letter.len_utf8();
        let last = pieces.last_mut();
        let was_emoji = last.as_ref().is_some_and(|last| last.is_emoji);
        let goes_on = is_joined || continues(letter);
        let is_emoji = if goes_on && last.is_some() { was_emoji } else { is_emoji(letter, next) };
        // Words of two scripts, such as Hebrew and Arabic, need different rules.
        let own = script_of(letter).filter(|_| is_rtl);
        let is_other = own.is_some() && script.is_some() && own != script;
        script = own.or(script);
        is_joined = letter == ZERO_WIDTH_JOINER;
        match last {
            Some(last) if last.is_emoji == is_emoji && !is_other => last.range.end = end,
            _ => pieces.push(Piece { range: start..end, is_rtl, is_emoji }),
        }
    }
    pieces
}

const ZERO_WIDTH_JOINER: char = '\u{200d}';
const AS_TEXT: char = '\u{fe0e}';
const AS_EMOJI: char = '\u{fe0f}';

/// If a character belongs to the one before it: a joiner, how to show it, the frame of a key, the tone of a
/// skin, or the letters of a flag.
fn continues(letter: char) -> bool {
    matches!(letter, ZERO_WIDTH_JOINER | AS_TEXT | AS_EMOJI | '\u{20e3}')
        || matches!(letter, '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
}

/// If a character is a picture in colour, unless the next one says that it is text. Unicode calls it
/// `Emoji_Presentation`. The old signs that have it stay the same, and the new ones are all in one place.
fn is_emoji(letter: char, next: Option<char>) -> bool {
    match next {
        Some(AS_EMOJI) => return true,
        Some(AS_TEXT) => return false,
        _ => {}
    }
    match letter {
        '\u{1f000}'..='\u{1faff}' => true,
        ..'\u{231a}' | '\u{2b56}'.. => false,
        _ => {
            "⌚⌛⏩⏪⏫⏬⏰⏳◽◾☔☕♈♉♊♋♌♍♎♏♐♑♒♓♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕"
                .contains(letter)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces as text, with `<` before those from right to left and `*` before emoji.
    fn seen(text: &str) -> Vec<String> {
        let sign = |piece: &Piece| {
            [if piece.is_rtl { "<" } else { "" }, if piece.is_emoji { "*" } else { "" }]
        };
        pieces(text).iter().map(|piece| sign(piece).concat() + &text[piece.range.clone()]).collect()
    }

    #[test]
    fn plain_text_is_one_piece() {
        assert_eq!(seen("Añé → Привет, 中文 ✔ ©"), ["Añé → Привет, 中文 ✔ ©"]);
        assert_eq!(seen(""), Vec::<String>::new());
    }

    #[test]
    fn a_picture_is_never_cut() {
        for picture in ["👋🏽", "👩\u{200d}💻", "🇪🇸🇵🇹", "❤\u{fe0f}", "1\u{fe0f}\u{20e3}", "👋🎉✅"]
        {
            assert_eq!(seen(&format!("a {picture} b")), ["a ", &format!("*{picture}"), " b"]);
        }
        assert_eq!(seen("❤ 👋\u{fe0e}"), ["❤ 👋\u{fe0e}"]);
    }

    #[test]
    fn the_order_is_the_one_on_the_screen() {
        assert_eq!(seen("Re: שלום world"), ["Re: ", "<שלום", " world"]);
        assert_eq!(seen("שלום SalmOS 24!"), ["<!", "SalmOS 24", "<שלום "]);
        assert_eq!(seen("שלום👋 سلام"), ["<سلام", "< ", "<*👋", "<שלום"]);
        assert_eq!(
            seen("a \u{202e}bc\u{202c} d").concat().replace('<', "").len(),
            "a bc d".len() + 6
        );
    }

    #[test]
    fn every_byte_is_in_one_piece() {
        let deep = "\u{202b}א\u{202a}b".repeat(3000);
        let texts =
            ["\u{200d}", "\u{202c}\u{2069}\u{fe0f}", "א\u{7}\u{0}b", "\u{2067}א", deep.as_str()];
        for text in texts {
            let mut ranges: Vec<_> = pieces(text).into_iter().map(|piece| piece.range).collect();
            ranges.sort_by_key(|range| range.start);
            let end = ranges.iter().fold(0, |at, range| {
                assert_eq!(at, range.start);
                range.end
            });
            assert_eq!(end, text.len());
        }
    }
}

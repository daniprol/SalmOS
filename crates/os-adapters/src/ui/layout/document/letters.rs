//! One line of a document as it is drawn: with spaces for its tabs, and in runs that each have one font.

use std::ops::Range;

use os_core::{Line, Mark, MarkLook};
use os_look::text::shape;

use crate::ui::font::{Font, closest_letter, text_length};

/// A tab goes on to the next column that can be divided by this.
const TAB: usize = 4;

/// Letters that look the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub range: Range<usize>,
    pub font: Font,
    pub looks: Vec<MarkLook>,
    /// Where it begins, from the start of the line.
    x: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Letters {
    /// Without tabs. All positions here are bytes of it, except where it says letters: those count in the
    /// document, where a tab is one.
    pub text: String,
    pub runs: Vec<Run>,
    /// Where each letter of the document begins, and the end.
    starts: Vec<usize>,
}

impl Letters {
    /// `font_of` says which font some looks need together. Signs such as `**` have no width unless `shows_signs`.
    pub fn new(
        line: &Line,
        colors: &[Mark],
        shows_signs: bool,
        font_of: impl Fn(&[MarkLook]) -> Font,
    ) -> Self {
        let signs = colors.iter().filter(|mark| !shows_signs && mark.look == MarkLook::Sign);
        let signs: Vec<&Mark> = signs.collect();
        let mut letters = Letters { text: String::new(), runs: Vec::new(), starts: vec![0] };
        let mut column = 0;
        for (index, letter) in line.text.chars().enumerate() {
            if signs.iter().any(|sign| (sign.from..sign.to).contains(&index)) {
                // It is still a letter of the document, only not of the picture.
            } else if letter == '\t' {
                let spaces = TAB - column % TAB;
                letters.text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            } else {
                // Anything else that can't be seen would have no width, and hide what the file has.
                letters.text.push(if letter.is_control() { '\u{fffd}' } else { letter });
                column += 1;
            }
            letters.starts.push(letters.text.len());
        }
        let marks: Vec<(Range<usize>, MarkLook)> = line
            .marks
            .iter()
            .chain(colors)
            .map(|mark| (letters.byte_of(mark.from)..letters.byte_of(mark.to), mark.look))
            .filter(|(range, _)| range.start < range.end)
            .collect();
        let mut cuts = vec![0, letters.text.len()];
        cuts.extend(marks.iter().flat_map(|(range, _)| [range.start, range.end]));
        cuts.sort_unstable();
        cuts.dedup();
        let mut x = 0.0;
        for ends in cuts.windows(2) {
            let range = ends[0]..ends[1];
            let over =
                marks.iter().filter(|(it, _)| it.start <= range.start && range.end <= it.end);
            let looks: Vec<MarkLook> = over.map(|(_, look)| *look).collect();
            let font = font_of(&looks);
            let next = x + text_length(font, &letters.text[range.clone()]);
            letters.runs.push(Run { range, font, looks, x });
            x = next;
        }
        letters
    }

    /// The place of a letter of the document. After the last one it is the end.
    pub fn byte_of(&self, letter: usize) -> usize {
        self.starts.get(letter).copied().unwrap_or(self.text.len())
    }

    /// The letter of the document at a place. In the middle of a tab it is the tab.
    pub fn letter_at(&self, byte: usize) -> usize {
        self.starts.partition_point(|start| *start <= byte).saturating_sub(1)
    }

    /// How far a place is from the start of the line.
    pub fn x_at(&self, byte: usize) -> f32 {
        let run = self.runs.iter().rev().find(|run| run.range.start <= byte);
        run.map_or(0.0, |run| {
            run.x + shape(&self.text[run.range.clone()], run.font).x_at(byte - run.range.start)
        })
    }

    /// The place between two letters of a row that is closest to `x` pixels from the start of the line.
    pub fn closest(&self, row: &Range<usize>, x: f32) -> usize {
        let is_in = |run: &&Run| run.range.start < row.end.max(row.start + 1) && run.x <= x;
        let run = self.runs.iter().rev().find(is_in);
        let Some(run) = run.or(self.runs.first()) else { return row.start };
        let at = closest_letter(run.font, &self.text[run.range.clone()], x - run.x);
        (run.range.start + at).clamp(row.start, row.end)
    }

    /// The rows of a line that is `width` pixels wide at most. They break after spaces, and in a word that is
    /// wider than that. The first one has `more` room.
    pub fn wrap(&self, width: f32, more: f32) -> Vec<Range<usize>> {
        // Each run is measured once, because a line can be very long.
        let shaped = |run: &Run| shape(&self.text[run.range.clone()], run.font);
        let shapes: Vec<_> = self.runs.iter().map(shaped).collect();
        let x_at = |byte: usize| {
            let after = self.runs.partition_point(|run| run.range.start <= byte);
            let Some(index) = after.checked_sub(1) else { return 0.0 };
            let run = &self.runs[index];
            run.x + shapes[index].x_at(byte - run.range.start)
        };
        let mut rows = Vec::new();
        let (mut start, mut start_x) = (0, 0.0);
        let mut after_word = 0;
        for (at, letter) in self.text.char_indices() {
            let end = at + letter.len_utf8();
            // Spaces may hang over the edge, where nobody sees them.
            if letter != ' '
                && x_at(end) - start_x > width + (if start == 0 { more } else { 0.0 })
                && at > start
            {
                let cut = if after_word > start { after_word } else { at };
                rows.push(start..cut);
                (start, start_x) = (cut, x_at(cut));
            }
            if letter == ' ' {
                after_word = end;
            }
        }
        rows.push(start..self.text.len());
        rows
    }
}

#[cfg(test)]
mod tests {
    use os_look::text::{Face, font};

    use super::*;

    const MONO: Font = font(Face::JetBrains, 10.0);
    const BOLD: Font = font(Face::InterSemi, 14.0);

    fn letters(text: &str, marks: &[(usize, usize)]) -> Letters {
        let marks =
            marks.iter().map(|(from, to)| Mark { from: *from, to: *to, look: MarkLook::Bold });
        let line = Line { marks: marks.collect(), ..Line::from(text) };
        Letters::new(&line, &[], true, |looks| if looks.is_empty() { MONO } else { BOLD })
    }

    #[test]
    fn a_tab_is_one_letter_and_goes_to_the_next_column() {
        let it = letters("a\tb\t\tç", &[]);
        assert_eq!(it.text, "a   b       ç");
        for letter in 0..=6 {
            assert_eq!(it.letter_at(it.byte_of(letter)), letter, "{letter}");
        }
        assert_eq!((it.letter_at(2), it.letter_at(3)), (1, 1), "in the middle of the first tab");
        assert_eq!(it.byte_of(99), it.text.len());
    }

    #[test]
    fn every_letter_is_found_where_it_is() {
        let it = letters("some bold wörds here", &[(5, 9), (7, 15)]);
        assert_eq!(it.runs.len(), 5);
        let row = 0..it.text.len();
        for (at, _) in it.text.char_indices() {
            assert_eq!(it.closest(&row, it.x_at(at) + 0.1), at);
        }
        assert_eq!(it.closest(&row, 9999.0), it.text.len());
        assert_eq!(it.closest(&(5..9), 0.0), 5);
    }

    #[test]
    fn hidden_signs_have_no_width_but_a_place() {
        let sign = |from, to| Mark { from, to, look: MarkLook::Sign };
        let signs = [sign(2, 4), sign(5, 7)];
        let of = |shows| Letters::new(&Line::from("a **b** c"), &signs, shows, |_| MONO);
        let hidden = of(false);
        assert_eq!((hidden.text.as_str(), of(true).text.as_str()), ("a b c", "a **b** c"));
        assert_eq!([2, 4, 5, 7, 8].map(|letter| hidden.byte_of(letter)), [2, 2, 3, 3, 4]);
        assert_eq!([2, 3].map(|byte| hidden.letter_at(byte)), [4, 7]);
    }

    #[test]
    fn rows_have_all_letters_and_fit() {
        let it = letters("a few words and a_very_long_word_that_is_too_wide end", &[(2, 11)]);
        let rows = it.wrap(100.0, 0.0);
        assert!(rows.len() > 3);
        assert_eq!(rows.iter().map(|row| &it.text[row.clone()]).collect::<String>(), it.text);
        for row in &rows {
            let end = row.start + it.text[row.clone()].trim_end().len();
            assert!(it.x_at(end) - it.x_at(row.start) <= 100.0, "{row:?}");
        }
        assert_eq!(letters("", &[]).wrap(100.0, 0.0).len(), 1);
    }
}

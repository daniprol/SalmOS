//! One line of a document as it is drawn: with spaces for its tabs, and in runs that each have one font.

#[cfg(test)]
mod tests;

use std::ops::Range;

use os_core::document::cells::{BREAK, CELL, PARAGRAPH};
use os_core::document::objects::Object;
use os_core::{Line, Mark, MarkLook, tr};
use os_look::text::shape;

use crate::ui::font::{Font, closest_letter, text_length};
use crate::ui::rect::px;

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
    /// The picture that its only letter stands for.
    pub picture: Option<PictureSize>,
}

/// A picture as large as it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureSize {
    /// Which one of [`os_core::Seen::pictures`] it is.
    pub at: usize,
    pub w: f32,
    pub h: f32,
    /// It has a row of its own.
    pub is_alone: bool,
}

/// What is in the text of a line where a picture shows.
pub const PICTURE: char = '\u{fffc}';

#[derive(Debug, Clone, PartialEq)]
pub struct Letters {
    /// Without tabs. All positions here are bytes of it, except where it says letters: those count in the
    /// document, where a tab is one.
    pub text: String,
    pub runs: Vec<Run>,
    /// Where each letter of the document begins, and the end.
    starts: Vec<usize>,
    /// Signs that end a row, a paragraph in a cell, or a cell. In the text each of them is a space.
    pub breaks: Vec<(usize, char)>,
}

/// What happens to letters that are no text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signs {
    /// Signs such as `**` are part of the text.
    Shown,
    /// They have no width.
    Hidden,
    /// There are none. Pictures and line breaks are letters of the file.
    Rich,
    /// The same on paper, where nobody has to see what begins a new page.
    Printed,
}

impl Letters {
    /// Words that say nothing about themselves.
    pub fn plain(text: &str, font_of: impl Fn(&[MarkLook]) -> Font) -> Self {
        Self::new(&Line::from(text), &[], Signs::Shown, font_of, |_, _| None)
    }

    /// `font_of` says which font some looks need together, and `picture_of` how large the picture of a letter is, in the
    /// cell with this number.
    pub fn new(
        line: &Line,
        colors: &[Mark],
        signs: Signs,
        font_of: impl Fn(&[MarkLook]) -> Font,
        picture_of: impl Fn(char, usize) -> Option<PictureSize>,
    ) -> Self {
        let is_hidden = |mark: &&Mark| signs == Signs::Hidden && mark.look == MarkLook::Sign;
        let hidden: Vec<&Mark> = colors.iter().filter(is_hidden).collect();
        let (text, starts) = (String::new(), vec![0]);
        let mut letters = Letters { text, runs: Vec::new(), starts, breaks: Vec::new() };
        let mut objects = Vec::new();
        let (mut pictures, mut cell) = (Vec::new(), 0);
        let is_rich = matches!(signs, Signs::Rich | Signs::Printed);
        let mut column = 0;
        for (index, letter) in line.text.chars().enumerate() {
            if hidden.iter().any(|sign| (sign.from..sign.to).contains(&index)) {
                // It is still a letter of the document, only not of the picture.
            } else if letter == '\t' {
                let spaces = TAB - column % TAB;
                letters.text.extend(std::iter::repeat_n(' ', spaces));
                column += spaces;
            } else if is_rich && matches!(letter, CELL | PARAGRAPH | BREAK) {
                cell += usize::from(letter == CELL);
                letters.breaks.push((letters.text.len(), letter));
                letters.text.push(' ');
                column = 0;
            } else if let Some(object) = Object::with_number(letter).filter(|_| is_rich) {
                let start = letters.text.len();
                if let Some(picture) = picture_of(letter, cell) {
                    letters.text.push(PICTURE);
                    pictures.push((start, picture));
                } else if signs != Signs::Printed || object.0 != Object::PageBreak {
                    letters.text.push_str(&words_for(object));
                }
                objects.push((start..letters.text.len(), MarkLook::Comment));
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
            .chain(objects)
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
            let picture = pictures.iter().find(|(at, _)| *at == range.start).map(|(_, it)| *it);
            let w = picture.map(|picture| picture.w);
            let next = x + w.unwrap_or_else(|| text_length(font, &letters.text[range.clone()]));
            letters.runs.push(Run { range, font, looks, x, picture });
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
            let inside = byte - run.range.start;
            run.x
                + match run.picture {
                    Some(picture) if inside > 0 => picture.w,
                    Some(_) => 0.0,
                    None => shape(&self.text[run.range.clone()], run.font).x_at(inside),
                }
        })
    }

    /// The highest picture in a row.
    pub fn picture_h(&self, row: &Range<usize>) -> f32 {
        let inside = self.runs.iter().filter(|run| row.contains(&run.range.start));
        inside.filter_map(|run| run.picture).fold(0.0, |most, picture| most.max(picture.h))
    }

    /// The place between two letters of a row that is closest to `x` pixels from the start of the line.
    pub fn closest(&self, row: &Range<usize>, x: f32) -> usize {
        let is_in = |run: &&Run| run.range.start < row.end.max(row.start + 1) && run.x <= x;
        let run = self.runs.iter().rev().find(is_in);
        let Some(run) = run.or(self.runs.first()) else { return row.start };
        let at = match run.picture {
            Some(picture) if x - run.x > picture.w / 2.0 => run.range.len(),
            Some(_) => 0,
            None => closest_letter(run.font, &self.text[run.range.clone()], x - run.x),
        };
        (run.range.start + at).clamp(row.start, row.end)
    }

    /// The rows of a part of the line, `width` pixels wide at most, and whether each of them ends where somebody ended
    /// it. The others break after spaces, and in a word that is wider than that. The first one has `more` room.
    pub fn wrap(&self, part: Range<usize>, width: f32, more: f32) -> Vec<(Range<usize>, bool)> {
        let mut rows = Vec::new();
        let mut start = part.start;
        let breaks = self.breaks.iter().map(|(at, _)| *at).filter(|at| part.contains(at));
        for end in breaks.chain([part.end]) {
            let more = if start == part.start { more } else { 0.0 };
            let of_part = self.wrap_words(start..end, width, more);
            let count = of_part.len();
            rows.extend(of_part.into_iter().enumerate().map(|(at, row)| (row, at + 1 == count)));
            start = end + 1;
        }
        rows
    }

    /// How far a row is moved for its side of the page: `share` of the space that it leaves.
    pub fn space_before(&self, row: &Range<usize>, width: f32, share: f32) -> i32 {
        if share == 0.0 {
            return 0;
        }
        let end = row.start + self.text[row.clone()].trim_end_matches(' ').len();
        let free = width - (self.x_at(end) - self.x_at(row.start));
        px(free.max(0.0) * share)
    }

    fn wrap_words(&self, part: Range<usize>, width: f32, more: f32) -> Vec<Range<usize>> {
        // Each run is measured once, because a line can be very long.
        let shaped = |run: &Run| shape(&self.text[run.range.clone()], run.font);
        let shapes: Vec<_> = self.runs.iter().map(shaped).collect();
        let x_at = |byte: usize| {
            let after = self.runs.partition_point(|run| run.range.start <= byte);
            let Some(index) = after.checked_sub(1) else { return 0.0 };
            let run = &self.runs[index];
            match run.picture {
                Some(picture) if byte > run.range.start => run.x + picture.w,
                Some(_) => run.x,
                None => run.x + shapes[index].x_at(byte - run.range.start),
            }
        };
        let mut rows = Vec::new();
        let first = part.start;
        let (mut start, mut start_x) = (first, x_at(first));
        let mut after_word = first;
        for (at, letter) in self.text[part.clone()].char_indices() {
            let at = first + at;
            let end = at + letter.len_utf8();
            let is_here = |run: &&Run| run.range.start == at && run.picture.is_some();
            let picture = Some(letter).filter(|it| *it == PICTURE);
            let picture = picture.and_then(|_| self.runs.iter().find(is_here)?.picture);
            if picture.is_some_and(|picture| picture.is_alone) {
                if start < at {
                    rows.push(start..at);
                }
                if end < part.end {
                    rows.push(at..end);
                    (start, start_x, after_word) = (end, x_at(end), end);
                } else {
                    start = at;
                }
                continue;
            }
            // A row can end before a picture and after it.
            if picture.is_some() && at > start {
                after_word = at;
            }
            // Spaces may hang over the edge, where nobody sees them.
            if letter != ' '
                && x_at(end) - start_x > width + (if start == first { more } else { 0.0 })
                && at > start
            {
                let cut = if after_word > start { after_word } else { at };
                rows.push(start..cut);
                (start, start_x) = (cut, x_at(cut));
            }
            if letter == ' ' || picture.is_some() {
                after_word = end;
            }
        }
        rows.push(start..part.end);
        rows
    }
}

/// What stands on a page for something that is no text.
fn words_for((object, number): (Object, u32)) -> String {
    let name = match object {
        Object::Note => return format!("[{}]", number + 1),
        Object::Picture => tr("Picture"),
        Object::Equation => tr("Equation"),
        Object::PageBreak => tr("New page"),
        Object::Table => tr("Table"),
        Object::Other => tr("Object"),
    };
    format!("[{name}]")
}

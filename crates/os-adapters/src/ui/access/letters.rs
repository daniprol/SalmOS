//! Texts that people read letter by letter, and write in: inputs, editors and terminals.
//!
//! A screen reader gets such a text in runs. Here a run is a row on the screen, so that the arrow keys and the
//! voice go through the same rows. A run also knows which letter of the text each of its letters is.

use accesskit::{Node, NodeId, Role, TextDirection, TextPosition, TextSelection};
use os_core::Spot;
use os_look::text::shape;

use super::writer::Writer;
use super::{Goal, bounds};
use crate::ui::font::Font;
use crate::ui::layout::{TerminalPart, TextArea};
use crate::ui::rect::Rect;
use crate::ui::view_state::{Caret, WidgetKey};

/// The places of words in a run have to fit in a byte.
const MOST_LETTERS: usize = 200;
/// Rows of a terminal above those that show.
const EARLIER_ROWS: usize = 200;

/// The letters of one row.
#[derive(Debug, Default)]
pub struct Run {
    /// With the line break at its end, if there is one.
    pub text: String,
    pub line: usize,
    /// Which letter of the line each one is, and the place after the last one.
    pub letters: Vec<usize>,
    /// Where it is, and where each letter begins in it, if that is known. `None` when it doesn't show.
    pub place: Option<(Rect, Vec<f32>)>,
}

impl Run {
    /// A row of a text in which every letter counts. `first` is the number of its first letter.
    pub fn new(text: &str, line: usize, first: usize) -> Run {
        let count = text.chars().count();
        Run { text: text.into(), line, letters: (first..=first + count).collect(), place: None }
    }

    /// `rect` begins where the first letter does.
    pub fn at(mut self, rect: Rect, font: Font) -> Run {
        let words = self.text.trim_end_matches('\n');
        let shaped = shape(words, font);
        let mut starts: Vec<f32> = words.char_indices().map(|(at, _)| shaped.x_at(at)).collect();
        starts.resize(self.text.chars().count() + 1, shaped.x_at(words.len()));
        self.place = Some((rect, starts));
        self
    }
}

impl Writer<'_> {
    /// Puts the runs into the node of the text. `selection` goes from its anchor to the caret.
    pub fn write_letters(
        &mut self,
        node: &mut Node,
        key: &WidgetKey,
        runs: Vec<Run>,
        selection: Option<(Spot, Spot)>,
    ) {
        let mut ids = Vec::new();
        // For the caret: the number of a run, its line and its letters.
        let mut known: Vec<(NodeId, usize, Vec<usize>)> = Vec::new();
        let mut breaks = std::collections::HashSet::new();
        for run in runs {
            let letters: Vec<char> = run.text.chars().collect();
            // A text without letters has a run too, for the caret.
            let parts = letters.len().div_ceil(MOST_LETTERS).max(1);
            let part_ids: Vec<_> =
                (0..parts).map(|at| self.id(("run", key, ids.len() + at))).collect();
            for (at, id) in part_ids.iter().enumerate() {
                let start = at * MOST_LETTERS;
                let end = (start + MOST_LETTERS).min(letters.len());
                let mut part = node_of(&letters[start..end]);
                if let Some((rect, starts)) = &run.place {
                    place(&mut part, *rect, starts.get(start..=end).unwrap_or_default());
                }
                if at > 0 {
                    part.set_previous_on_line(part_ids[at - 1]);
                }
                if let Some(next) = part_ids.get(at + 1) {
                    part.set_next_on_line(*next);
                }
                let numbers = run.letters[start..=end].to_vec();
                let letters_here = numbers.clone();
                let goal =
                    Goal::Letters { key: key.clone(), line: run.line, letters: letters_here };
                self.add_letters(*id, part, goal);
                known.push((*id, run.line, numbers));
                if letters[start..end].last() == Some(&'\n') {
                    breaks.insert(*id);
                }
            }
            ids.extend(part_ids);
        }
        node.set_children(ids);
        let position = |spot: Spot| {
            let is_before = |(_, line, letters): &&(NodeId, usize, Vec<usize>)| {
                (*line, letters[0]) <= (spot.line, spot.letter)
            };
            let (node, _, letters) = known.iter().rev().find(is_before)?;
            let at = letters.partition_point(|letter| *letter < spot.letter);
            // After a line break the caret is in the next run.
            let most = letters.len() - 1 - usize::from(breaks.contains(node));
            Some(TextPosition { node: *node, character_index: at.min(most) })
        };
        if let Some((anchor, focus)) = selection
            && let (Some(anchor), Some(focus)) = (position(anchor), position(focus))
        {
            node.set_text_selection(TextSelection { anchor, focus });
        }
    }
}

fn node_of(letters: &[char]) -> Node {
    let mut node = Node::new(Role::TextRun);
    node.set_value(letters.iter().collect::<String>());
    node.set_character_lengths(letters.iter().map(|it| it.len_utf8() as u8).collect::<Vec<_>>());
    let is_start = |at: &usize| {
        let is_space = |at: usize| letters[at].is_whitespace();
        !is_space(*at) && (*at == 0 || is_space(*at - 1))
    };
    let starts = (0..letters.len()).filter(is_start).map(|at| at as u8);
    node.set_word_starts(starts.collect::<Vec<_>>());
    node.set_text_direction(TextDirection::LeftToRight);
    node
}

/// `starts` has one place more than there are letters.
fn place(node: &mut Node, rect: Rect, starts: &[f32]) {
    let mut bounds = bounds(rect);
    let (Some(first), Some(last)) = (starts.first(), starts.last()) else {
        node.set_bounds(bounds);
        return;
    };
    bounds.x0 += f64::from(*first);
    bounds.x1 = bounds.x0 + f64::from(last - first);
    node.set_bounds(bounds);
    let letters = &starts[..starts.len() - 1];
    node.set_character_positions(letters.iter().map(|x| x - first).collect::<Vec<_>>());
    let widths = starts.windows(2).map(|two| two[1] - two[0]);
    node.set_character_widths(widths.collect::<Vec<_>>());
}

/// The rows of an input or an editor.
pub fn runs_of(area: &TextArea) -> Vec<Run> {
    let mut first = 0;
    let row = |(row, line): (usize, &std::ops::Range<usize>)| {
        let end = area.lines.get(row + 1).map_or(area.text.len(), |next| next.start);
        let run = Run::new(&area.text[line.start..end], 0, first);
        first += run.letters.len() - 1;
        let rect = area.line_rect(row);
        let is_shown = rect.bottom() > area.view.y && rect.y < area.view.bottom();
        if is_shown { run.at(rect, area.font) } else { run }
    };
    area.lines.iter().enumerate().map(row).collect()
}

/// A caret after the end of the text is at its end.
pub fn selection_of(caret: Caret, text: &str) -> (Spot, Spot) {
    let count = text.chars().count();
    let spot = |letter: usize| Spot { line: 0, letter: letter.min(count) };
    (spot(caret.anchor), spot(caret.position))
}

/// The last rows of a terminal, and what is selected there.
pub fn runs_of_terminal(part: &TerminalPart) -> (Vec<Run>, (Spot, Spot)) {
    let from = part.shown.start.saturating_sub(EARLIER_ROWS);
    let letters_before = |byte: usize| part.text[..byte].chars().count();
    let mut first = part.rows.get(from).map_or(0, |row| letters_before(row.range.start));
    let mut runs = Vec::new();
    for (index, row) in part.rows.iter().enumerate().skip(from) {
        let end = part.rows.get(index + 1).map_or(part.text.len(), |next| next.range.start);
        let run = Run::new(&part.text[row.range.start..end], 0, first);
        first += run.letters.len() - 1;
        let run = if part.shown.contains(&index) {
            let y = part.y + (index - part.shown.start) as i32 * part.line_h;
            run.at(Rect::new(part.x, y, 1, part.line_h), part.font)
        } else {
            run
        };
        runs.push(run);
    }
    let spot = |byte: usize| Spot { line: 0, letter: letters_before(byte) };
    (runs, (spot(part.selection.start), spot(part.selection.end)))
}

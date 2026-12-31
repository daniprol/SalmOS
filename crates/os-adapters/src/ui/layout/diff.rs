//! Where the lines of a `Diff` go: the old text beside the new one where there is room, and
//! otherwise one below the other.

use std::ops::Range;

use os_core::diff::same_ends;
use os_core::{DiffKind, DiffLine, tr_with};
use os_look::Theme;

use crate::ui::font::{Font, text_length};
use crate::ui::rect::px;

/// With less than this there is one column.
const LEAST_FOR_TWO: i32 = 620;
/// Nobody reads more, and each line costs time.
const MAX_LINES: usize = 2000;
const MAX_LETTERS: usize = 600;
/// Around the line number, and for the sign after it.
const NUMBER_PAD: i32 = 8;
const SIGN_LETTERS: i32 = 2;
/// Above and below the name of a file, together.
const HEADING_PAD: i32 = 12;
const TAB: &str = "    ";

#[derive(Debug, Clone, PartialEq)]
pub struct DiffPart {
    pub rows: Vec<DiffRow>,
    pub font: Font,
    pub letter_w: f32,
    pub line_h: i32,
    /// The room for the line number, and from the edge to the text.
    pub number_w: i32,
    pub text_x: i32,
    /// The widths of the columns. The second is 0 when there is only one.
    pub columns: [i32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiffRow {
    /// From the top of the widget.
    pub y: i32,
    pub h: i32,
    pub content: RowContent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RowContent {
    File(String),
    Skipped(String),
    Lines([Option<DiffCell>; 2]),
}

/// A line of a file, in as many pieces as it needs.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffCell {
    pub kind: DiffKind,
    pub number: Option<u32>,
    pub pieces: Vec<String>,
    /// The letters that are not the same on the other side.
    pub changed: Range<usize>,
}

impl DiffPart {
    pub fn new(lines: &[DiffLine], width: i32, theme: &Theme) -> Self {
        let font = theme.mono.size(theme.mono.size.min(12.5 * theme.sizes.code));
        let letter_w = text_length(font, "0").max(1.0);
        let is_change = |kind| lines.iter().any(|line| line.kind == kind);
        // A new file has nothing to compare it with.
        let has_two =
            width >= LEAST_FOR_TWO && is_change(DiffKind::Added) && is_change(DiffKind::Removed);
        let left = if has_two { width / 2 } else { width };
        let columns = [left, if has_two { width - left } else { 0 }];
        let highest = lines.iter().filter_map(|line| line.number).max().unwrap_or(0);
        let digits = highest.max(99).to_string().len() as f32;
        let number_w = (digits * letter_w).ceil() as i32 + NUMBER_PAD * 2;
        let mut part = DiffPart {
            rows: Vec::new(),
            font,
            letter_w,
            line_h: px(theme.line_of(font)).max(1),
            number_w,
            text_x: number_w + (SIGN_LETTERS as f32 * letter_w).ceil() as i32,
            columns,
        };
        part.write_all(&lines[..lines.len().min(MAX_LINES)], theme);
        if lines.len() > MAX_LINES {
            let more = tr_with("{count} more lines", &[("count", &(lines.len() - MAX_LINES))]);
            part.add(RowContent::Skipped(more), part.line_h);
        }
        part
    }

    pub fn height(&self) -> i32 {
        self.rows.last().map_or(0, |row| row.y + row.h)
    }

    fn add(&mut self, content: RowContent, h: i32) {
        let y = self.height();
        self.rows.push(DiffRow { y, h, content });
    }

    fn write_all(&mut self, lines: &[DiffLine], theme: &Theme) {
        // How many lines the new file is longer up to here.
        let mut longer = 0;
        let mut rest = lines;
        while let Some(line) = rest.first() {
            match line.kind {
                DiffKind::File => {
                    longer = 0;
                    let h = px(theme.line_h) + HEADING_PAD;
                    self.add(RowContent::File(line.text.clone()), h);
                    rest = &rest[1..];
                }
                DiffKind::Skipped => {
                    self.add(RowContent::Skipped(line.text.clone()), self.line_h);
                    rest = &rest[1..];
                }
                DiffKind::Same => {
                    self.write_same(line, longer);
                    rest = &rest[1..];
                }
                DiffKind::Added | DiffKind::Removed => {
                    let is_change =
                        |line: &&DiffLine| matches!(line.kind, DiffKind::Added | DiffKind::Removed);
                    let (changes, others) =
                        rest.split_at(rest.iter().take_while(is_change).count());
                    let (removed, added): (Vec<_>, Vec<_>) =
                        changes.iter().partition(|line| line.kind == DiffKind::Removed);
                    longer += added.len() as i64 - removed.len() as i64;
                    self.write_change(&removed, &added);
                    rest = others;
                }
            }
        }
    }

    fn write_same(&mut self, line: &DiffLine, longer: i64) {
        let new = self.cell(line, 1, 0..0);
        if self.columns[1] == 0 {
            return self.add_lines([Some(new), None]);
        }
        let mut old = self.cell(line, 0, 0..0);
        old.number = line.number.and_then(|number| u32::try_from(i64::from(number) - longer).ok());
        self.add_lines([Some(old), Some(new)]);
    }

    /// The first removed line belongs to the first added one, and so on.
    fn write_change(&mut self, removed: &[&DiffLine], added: &[&DiffLine]) {
        let changed = |index: usize| match (removed.get(index), added.get(index)) {
            (Some(old), Some(new)) => different(&clean(&old.text), &clean(&new.text)),
            _ => (0..0, 0..0),
        };
        let old = |index: usize| Some((*removed.get(index)?, changed(index).0));
        let new = |index: usize| Some((*added.get(index)?, changed(index).1));
        if self.columns[1] > 0 {
            for index in 0..removed.len().max(added.len()) {
                let left = old(index).map(|(line, changed)| self.cell(line, 0, changed));
                let right = new(index).map(|(line, changed)| self.cell(line, 1, changed));
                self.add_lines([left, right]);
            }
            return;
        }
        // Lines that only go on, such as rows of a table with one more cell: what is new shows at once.
        let goes_on = |(old, new): (&&DiffLine, &&DiffLine)| new.text.starts_with(&*old.text);
        if removed.len() == added.len() && removed.iter().zip(added).all(goes_on) {
            for (line, changed) in (0..added.len()).flat_map(|at| [old(at), new(at)]).flatten() {
                let cell = self.cell(line, 0, changed);
                self.add_lines([Some(cell), None]);
            }
            return;
        }
        let old = (0..removed.len()).filter_map(old);
        for (line, changed) in old.chain((0..added.len()).filter_map(new)) {
            let cell = self.cell(line, 0, changed);
            self.add_lines([Some(cell), None]);
        }
    }

    fn add_lines(&mut self, cells: [Option<DiffCell>; 2]) {
        let pieces = cells.iter().flatten().map(|cell| cell.pieces.len()).max().unwrap_or(1);
        self.add(RowContent::Lines(cells), pieces as i32 * self.line_h);
    }

    /// Lines are cut at the edge, also inside words, so that code stays as it was written.
    fn cell(&self, line: &DiffLine, column: usize, changed: Range<usize>) -> DiffCell {
        let width = if self.columns[1] > 0 { self.columns[column] } else { self.columns[0] };
        let room = (width - self.text_x - NUMBER_PAD).max(0) as f32;
        let mut letters: Vec<char> = clean(&line.text).chars().take(MAX_LETTERS + 1).collect();
        if letters.len() > MAX_LETTERS {
            letters[MAX_LETTERS] = '…';
        }
        let pieces = letters.chunks(self.letters_in(room)).map(|piece| piece.iter().collect());
        let mut pieces: Vec<String> = pieces.collect();
        if pieces.is_empty() {
            pieces.push(String::new());
        }
        DiffCell { kind: line.kind, number: line.number, pieces, changed }
    }

    fn letters_in(&self, room: f32) -> usize {
        ((room / self.letter_w) as usize).max(8)
    }

    /// How many letters are in a full piece of a line in this column.
    pub fn letters_per_piece(&self, column: usize) -> usize {
        self.letters_in((self.columns[column] - self.text_x - NUMBER_PAD).max(0) as f32)
    }
}

fn clean(text: &str) -> String {
    let text = text.trim_end_matches(['\n', '\r']).replace('\t', TAB);
    text.replace(|letter: char| letter.is_control(), " ")
}

/// The letters in the middle of two lines that are not the same. Empty when the lines have little in
/// common, because then all of both is new.
fn different(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let (old, new): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let shorter = old.len().min(new.len());
    let (start, end) = same_ends(&old, &new, |a, b| a == b);
    let indent = old.iter().take_while(|letter| **letter == ' ').count();
    if (start + end).saturating_sub(indent) * 3 < shorter {
        return (0..0, 0..0);
    }
    (start..old.len() - end, start..new.len() - end)
}

//! From places in a document to places on the screen, and back.

use os_core::{DocumentLook, Spot};

use super::{DocumentPart, DocumentRow};
use crate::ui::rect::{Rect, px};

/// How many letters stay between the caret and the edge when long lines move left.
const BESIDE_CARET: f32 = 4.0;

impl DocumentPart {
    /// Lines that don't wrap move left, so that the caret shows.
    pub(super) fn move_across(&mut self, shows_caret: bool) {
        if self.look != DocumentLook::Code {
            self.place.across = 0;
            return;
        }
        if let Some(caret) = self.caret_rect().filter(|_| shows_caret) {
            let at = caret.x - self.view.x;
            let room = px(caret.h as f32 * BESIDE_CARET / 2.0).min(self.view.w / 4);
            let least = (at + room - self.view.w).max(0);
            // Whatever fits without moving is shown from its start.
            let most = if least == 0 { 0 } else { (at - room).max(least) };
            self.place.across = self.place.across.clamp(least, most);
        }
        for row in self.rows.iter_mut().chain(&mut self.gone) {
            row.rect.x -= self.place.across;
            row.rect.w += self.place.across;
        }
    }

    /// The cell of a table that the keyboard is in. `None` when its row doesn't show.
    pub(super) fn caret_cell(&self) -> Option<Rect> {
        let spot = self.selection.to;
        let sheet = self.sheet.as_ref()?;
        if let Some((_, place, _)) = sheet.large.iter().find(|(large, ..)| large.has(spot)) {
            return Some(*place);
        }
        let row = self.rows.iter().rfind(|row| row.line <= spot.line)?;
        let is_here = row.line + (row.rect.h / self.row_h) as usize > spot.line;
        sheet.cell(row, spot.letter).filter(|_| is_here)
    }

    /// The place of the row with the caret among all rows. `None` when its line doesn't show.
    fn caret_row(&self) -> Option<usize> {
        let spot = self.selection.to;
        let first = self.rows.iter().position(|row| row.line == spot.line)?;
        let count = self.rows[first..].iter().take_while(|row| row.line == spot.line).count();
        // The first row of a line can be above the view, but its letters are the same in all of them.
        Some(first + row_of(&self.rows[first..first + count], spot.letter)?)
    }

    /// `None` when its line doesn't show.
    pub(super) fn caret_rect(&self) -> Option<Rect> {
        let spot = self.selection.to;
        let row = &self.rows[self.caret_row()?];
        let letters = row.letters.as_ref()?;
        let byte = letters.byte_of(spot.letter);
        if byte < row.range.start {
            return None;
        }
        let x = row.rect.x + px(letters.x_at(byte) - letters.x_at(row.range.start));
        let words = row.words();
        let h = px(row.font.size * 1.35).min(words.h);
        Some(Rect::new(x, words.y + (words.h - h) / 2, 1, h))
    }

    /// The place in the row above or below the caret, as close to `x` as possible. `None` at the ends of the
    /// document, and when the caret doesn't show.
    pub fn beside_caret(&self, down: bool, x: i32) -> Option<Spot> {
        self.caret?;
        let at = self.caret_row()?;
        let here = &self.rows[at];
        // At the end of a cell the next row is the one below it, and not the one beside it.
        let is_next = |row: &&DocumentRow| row.line != here.line || row.is_beside(here);
        let row = match down {
            true => self.rows[at + 1..].iter().find(is_next)?,
            false => self.rows[..at].iter().rev().find(is_next)?,
        };
        if row.cell.is_none() || row.is_beside(here) {
            return Some(self.spot_in(row, x));
        }
        let edge = row.cell.filter(|_| !down).map_or(row.rect.y, |cell| cell.bottom() - 1);
        Some(self.spot_at(x, edge))
    }

    /// The place in the text that is closest to a point.
    pub fn spot_at(&self, x: i32, y: i32) -> Spot {
        let above = self.rows.iter().rev().find(|row| row.top() <= y);
        let Some(row) = above.or(self.rows.first()) else { return Spot::default() };
        if row.cell.is_none() {
            return self.spot_in(row, x);
        }
        // The cells of a row are beside each other.
        let away = |row: &&DocumentRow| {
            row.cell.map_or(0, |cell| (cell.x - x).max(x - cell.right() + 1).max(0))
        };
        let cells = self.rows.iter().filter(|it| it.line == row.line);
        let Some(closest) = cells.min_by_key(away) else { return Spot::default() };
        let in_cell = self.rows.iter().filter(|it| it.is_beside(closest));
        let row = in_cell.rev().find(|row| row.rect.y <= y).unwrap_or(closest);
        self.spot_in(row, x)
    }

    fn spot_in(&self, row: &DocumentRow, x: i32) -> Spot {
        if let Some(sheet) = &self.sheet {
            return sheet.whole_cell(Spot { line: row.line, letter: sheet.column_at(x) });
        }
        let Some(letters) = &row.letters else { return Spot { line: row.line, letter: 0 } };
        let from_start = x.saturating_sub(row.rect.x) as f32 + letters.x_at(row.range.start);
        let mut byte = letters.closest(&row.range, from_start);
        // The end of a row that goes on is the start of the next one, so this is before its last letter.
        if byte == row.range.end && !row.is_last {
            let last = letters.text[row.range.clone()].char_indices().next_back();
            byte = last.map_or(byte, |(at, _)| row.range.start + at);
        }
        Spot { line: row.line, letter: letters.letter_at(byte) }
    }

    /// The part of a row that is selected. A line break shows as some space.
    pub fn selected_in(&self, row: &DocumentRow) -> Option<Rect> {
        let (from, to) = self.selection.ends();
        let letters = row.letters.as_ref()?;
        if from == to || row.line < from.line || row.line > to.line {
            return None;
        }
        let start = if row.line == from.line { letters.byte_of(from.letter) } else { 0 };
        let goes_on = row.line < to.line;
        let end = if goes_on { letters.text.len() } else { letters.byte_of(to.letter) };
        let (start, end) = (start.max(row.range.start), end.min(row.range.end));
        let has_break = goes_on && row.is_last;
        if start > end || start == end && !has_break {
            return None;
        }
        let x_at = |byte| row.rect.x + px(letters.x_at(byte) - letters.x_at(row.range.start));
        let more = if has_break { px(row.font.size * 0.5) } else { 0 };
        Some(Rect::new(x_at(start), row.rect.y, x_at(end) - x_at(start) + more, row.rect.h))
    }
}

/// The row of a line that has this letter, among the rows of that line.
pub(super) fn row_of(rows: &[DocumentRow], letter: usize) -> Option<usize> {
    let byte = rows.first()?.letters.as_ref().map_or(0, |it| it.byte_of(letter));
    Some(rows.iter().rposition(|row| row.range.start <= byte).unwrap_or(0))
}

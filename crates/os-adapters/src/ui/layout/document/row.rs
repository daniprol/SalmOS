//! One row of a document on the screen.

use std::ops::Range;
use std::rc::Rc;

use super::Letters;
use super::look::AROUND_PICTURE;
use crate::ui::font::Font;
use crate::ui::rect::{Rect, px};

/// A row on the screen. A line has several when it is wrapped.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentRow {
    pub line: usize,
    /// `None` for a line that is not here yet, and in a table, which has [`super::Sheet::cells`].
    /// All rows of a line share them, because it can be very long.
    pub letters: Option<Rc<Letters>>,
    /// The part of the letters that is in this row.
    pub range: Range<usize>,
    /// From the left edge of the text to the right one of the view.
    pub rect: Rect,
    /// How high its words are, at the bottom of it. A picture can make it higher.
    pub words_h: i32,
    /// Whether it is the last row of its line, or of a part of it that somebody ended.
    pub is_last: bool,
    pub font: Font,
    /// The whole cell that it is in, on a page that has tables.
    pub cell: Option<Rect>,
}

impl DocumentRow {
    pub fn move_by(&mut self, x: i32, y: i32) {
        let places = [Some(&mut self.rect), self.cell.as_mut()];
        for place in places.into_iter().flatten() {
            (place.x, place.y) = (place.x + x, place.y + y);
        }
    }

    /// The part of it with the words.
    pub fn words(&self) -> Rect {
        Rect { y: self.rect.bottom() - self.words_h, h: self.words_h, ..self.rect }
    }

    /// The pictures in it, by their numbers in [`os_core::Seen::pictures`], and their places.
    pub fn pictures(&self) -> impl Iterator<Item = (usize, Rect)> {
        let letters = self.letters.as_ref();
        letters.into_iter().flat_map(move |letters| {
            let start = letters.x_at(self.range.start);
            let runs = letters.runs.iter().filter(|run| self.range.contains(&run.range.start));
            runs.filter_map(move |run| {
                let picture = run.picture?;
                let (w, h) = (px(picture.w).max(1), px(picture.h).max(1));
                let x = self.rect.x + px(letters.x_at(run.range.start) - start);
                Some((picture.at, Rect::new(x, self.rect.bottom() - AROUND_PICTURE - h, w, h)))
            })
        })
    }

    /// Where it begins, or where its cell does.
    pub(super) fn top(&self) -> i32 {
        self.cell.map_or(self.rect.y, |cell| cell.y)
    }

    pub(super) fn is_beside(&self, other: &DocumentRow) -> bool {
        (self.line, self.cell) == (other.line, other.cell)
    }
}

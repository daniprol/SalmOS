//! The lines of a document as rows, and how far up they are. Only the lines around the view are looked at.

use os_core::{DocumentLook, Line, LineKind, MarkLook, Seen, Spot};
use os_look::Theme;

use super::look::{LineLook, inset_of};
use super::{DocumentPlace, DocumentRow, Letters, row_of};
use crate::ui::rect::{Rect, px};

/// What the rows are made of.
pub(super) struct Paper<'a> {
    pub seen: &'a Seen,
    /// How many lines somebody can go to.
    pub total: usize,
    pub look: DocumentLook,
    pub theme: &'a Theme,
    /// The line where the person writes. It shows its signs.
    pub written: Option<usize>,
    /// Rows are not wider. `None` when lines don't wrap.
    pub wrap_w: Option<i32>,
    /// The space above the first line and below the last one, which scrolls with them.
    pub pad: i32,
}

impl Paper<'_> {
    fn line(&self, line: usize) -> Option<&Line> {
        self.seen.lines.get(line.checked_sub(self.seen.first)?)
    }

    /// The rows of a line, with `rect.y` from its top, and its height.
    pub fn rows(&self, index: usize) -> (Vec<DocumentRow>, i32) {
        let line = self.line(index);
        let kind = self.seen.kind(index);
        let mut look = LineLook::of(kind, self.look, self.theme);
        if self.look == DocumentLook::Page {
            look.indent += line.map_or(0, |line| inset_of(kind, &line.text));
        }
        let colors = self.seen.colors.get(index.wrapping_sub(self.seen.first));
        let colors = colors.map_or(&[][..], Vec::as_slice);
        // In code all signs are part of the text.
        let shows_signs = self.look != DocumentLook::Page || self.written == Some(index);
        let letters =
            line.map(|line| Letters::new(line, colors, shows_signs, |looks| look.font_of(looks)));
        // What says that a line is a title hangs beside it, so that the words don't move when it shows.
        let hangs = colors.first().filter(|mark| {
            shows_signs
                && self.look == DocumentLook::Page
                && mark.look == MarkLook::Sign
                && look.has_start
        });
        let hangs = letters.as_ref().zip(hangs).map_or(0.0, |(letters, sign)| {
            letters.x_at(letters.byte_of(sign.to)) - letters.x_at(letters.byte_of(sign.from))
        });
        let ranges = match (&letters, self.wrap_w) {
            (Some(letters), Some(width)) => {
                letters.wrap((width - look.indent).max(1) as f32, hangs)
            }
            (letters, _) => {
                let end = letters.as_ref().map_or(0, |letters| letters.text.len());
                std::iter::once(0..end).collect()
            }
        };
        let mut y = look.above + if index == 0 { self.pad } else { 0 };
        let count = ranges.len();
        let rows = ranges.into_iter().enumerate().map(|(at, range)| {
            let left = look.indent - if at == 0 { px(hangs) } else { 0 };
            let rect = Rect::new(left, y, 0, look.row_h);
            y += look.row_h;
            let is_last = at + 1 == count;
            DocumentRow {
                line: index,
                letters: letters.clone(),
                range,
                rect,
                is_last,
                font: look.font,
            }
        });
        let rows = rows.collect();
        (rows, y + if index + 1 == self.total { self.pad } else { 0 })
    }

    /// The rows from a place on, where they are on the screen, down to the one below it. The first is the one
    /// above that place.
    pub fn rows_from(&self, place: DocumentPlace, view: Rect) -> Vec<DocumentRow> {
        let mut rows = Vec::new();
        let mut y = view.y - place.above;
        let mut is_beyond = false;
        for line in place.line.saturating_sub(1)..self.total {
            if is_beyond {
                break;
            }
            let (mut of_line, h) = self.rows(line);
            if line < place.line {
                y -= h;
            }
            is_beyond = y >= view.bottom();
            for row in &mut of_line {
                (row.rect.x, row.rect.y) = (row.rect.x + view.x, row.rect.y + y);
                row.rect.w = (view.right() - row.rect.x).max(0);
            }
            rows.append(&mut of_line);
            y += h;
        }
        rows
    }

    fn height(&self, line: usize) -> i32 {
        // Nothing wraps, so nothing has to be measured.
        if self.wrap_w.is_none() {
            let look = LineLook::of(LineKind::Plain, self.look, self.theme);
            let ends = i32::from(line == 0) + i32::from(line + 1 == self.total);
            return look.row_h + ends * self.pad;
        }
        self.rows(line).1
    }

    /// The place where `line` ends at the bottom, or `below` pixels above it.
    pub fn ending_with(&self, line: usize, view_h: i32, below: i32) -> DocumentPlace {
        let mut above = self.height(line) + below - view_h;
        let mut line = line;
        while above < 0 && line > 0 {
            line -= 1;
            above += self.height(line);
        }
        DocumentPlace { line, above: above.max(0), across: 0 }
    }

    /// The same place, with the line that really is at the top.
    pub fn settled(&self, place: DocumentPlace) -> DocumentPlace {
        let last = self.total.saturating_sub(1);
        let DocumentPlace { mut line, mut above, across } = place;
        if line > last {
            (line, above) = (last, 0);
        }
        while above < 0 && line > 0 {
            line -= 1;
            above += self.height(line);
        }
        let mut h = self.height(line);
        while above >= h && line < last {
            above -= h;
            line += 1;
            h = self.height(line);
        }
        DocumentPlace { line, above: above.max(0), across }
    }

    /// Moves as little as possible so that a row of a line shows. A place far away ends in the middle.
    pub fn showing(&self, place: DocumentPlace, spot: Spot, view_h: i32) -> DocumentPlace {
        let line = spot.line.min(self.total.saturating_sub(1));
        let (rows, _) = self.rows(line);
        let row = row_of(&rows, spot.letter).map_or(Rect::default(), |at| rows[at].rect);
        let least_h = LineLook::of(LineKind::Plain, self.look, self.theme).row_h;
        let is_far = line.abs_diff(place.line) as i64 * i64::from(least_h) > i64::from(view_h) * 2;
        if is_far {
            let middle = self.height(line) - row.y - row.h / 2;
            return self.ending_with(line, view_h, view_h / 2 - middle);
        }
        if line < place.line || line == place.line && row.y < place.above {
            let above = if line == 0 && row.y <= self.pad { 0 } else { row.y };
            return DocumentPlace { line, above, ..place };
        }
        let top: i32 = (place.line..line).map(|line| self.height(line)).sum::<i32>() - place.above;
        let hidden = top + row.bottom() - view_h;
        if hidden <= 0 {
            place
        } else {
            self.settled(DocumentPlace { above: place.above + hidden, ..place })
        }
    }
}

//! The lines of a document as rows, and how far up they are. Only the lines around the view are looked at.

use std::rc::Rc;

use os_core::{Align, DocumentLook, Line, LineKind, MarkLook, PictureInText, Seen, Spot};
use os_look::Theme;

use super::letters::Signs;
use super::look::{LineLook, inset_of, rich_indent};
use super::page_table::{rooms_in_cells, rows_in_cells};
use super::{DocumentPlace, DocumentRow, Letters, PictureSize, row_of};
use crate::ui::rect::{Rect, px};

/// What the rows are made of.
pub(in crate::ui) struct Paper<'a> {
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
    /// Whether it is for a printer.
    pub is_print: bool,
    /// No picture is higher.
    pub most_h: f32,
}

impl Paper<'_> {
    fn line(&self, line: usize) -> Option<&Line> {
        self.seen.lines.get(line.checked_sub(self.seen.first)?)
    }

    /// What an older version had right before a line, and below the last one.
    fn gone(&self, at: usize) -> &[String] {
        let change = self.seen.changes.iter().find(|change| change.at == at);
        change.map_or(&[], |change| &change.old)
    }

    fn gone_h(&self, at: usize) -> i32 {
        self.gone(at).len() as i32 * LineLook::of(LineKind::Plain, self.look, self.theme).row_h
    }

    fn gone_below(&self, line: usize) -> i32 {
        if line + 1 == self.seen.total { self.gone_h(line + 1) } else { 0 }
    }

    /// Rows for the lines that are gone, down from `y`. They have no place in the text.
    fn gone_rows(&self, at: usize, view: Rect, y: i32) -> impl Iterator<Item = DocumentRow> {
        let look = LineLook::of(LineKind::Plain, self.look, self.theme);
        self.gone(at).iter().enumerate().map(move |(row, text)| {
            let letters = Letters::plain(text, |looks| look.font_of(looks));
            let rect = Rect::new(view.x, y + row as i32 * look.row_h, view.w, look.row_h);
            let range = 0..letters.text.len();
            let letters = Some(Rc::new(letters));
            let font = look.font;
            let words_h = rect.h;
            DocumentRow { line: at, letters, range, rect, words_h, is_last: true, font, cell: None }
        })
    }

    /// The picture of a letter as large as the file says, or smaller so that it fits.
    fn picture(&self, letter: char, room: f32) -> Option<PictureSize> {
        let at = self.seen.pictures.iter().position(|picture| picture.letter == letter)?;
        let PictureInText { w, h, is_alone, .. } = self.seen.pictures[at];
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let scale = (room / w).min(self.most_h / h).min(1.0);
        Some(PictureSize { at, w: w * scale, h: h * scale, is_alone })
    }

    /// The rows of a line, with `rect.y` from its top, and its height.
    pub fn rows(&self, index: usize) -> (Vec<DocumentRow>, i32) {
        let line = self.line(index);
        let kind = self.seen.kind(index);
        let mut look = LineLook::within(self.wrap_w, kind, self.look, self.theme);
        if self.look == DocumentLook::Page {
            look.indent = match line {
                Some(line) if self.seen.is_rich => {
                    rich_indent(&look, line, self.seen.number(index))
                }
                Some(line) => look.indent + inset_of(kind, &line.text),
                None => look.indent,
            };
        }
        let colors = self.seen.colors.get(index.wrapping_sub(self.seen.first));
        let colors = colors.map_or(&[][..], Vec::as_slice);
        // In code all signs are part of the text.
        let shows_signs = self.look != DocumentLook::Page || self.written == Some(index);
        let signs = match shows_signs {
            _ if self.seen.is_rich && self.is_print => Signs::Printed,
            _ if self.seen.is_rich => Signs::Rich,
            true => Signs::Shown,
            false => Signs::Hidden,
        };
        let cells = line.filter(|_| kind == LineKind::Row && !self.seen.pictures.is_empty());
        let cells = cells.zip(self.wrap_w);
        let rooms = cells.map_or(Vec::new(), |(line, room)| rooms_in_cells(line, &look, room));
        let picture_of = |letter, cell: usize| {
            let room = self.wrap_w.map_or(f32::MAX, |width| (width - look.indent).max(1) as f32);
            self.picture(letter, rooms.get(cell).copied().unwrap_or(room))
        };
        let letters = line
            .map(|line| Letters::new(line, colors, signs, |looks| look.font_of(looks), picture_of))
            .map(Rc::new);
        let above = look.above + self.gone_h(index) + if index == 0 { self.pad } else { 0 };
        let below = if index + 1 == self.total { self.pad } else { 0 } + self.gone_below(index);
        if let (LineKind::Row, true, Some(width)) = (kind, self.seen.is_rich, self.wrap_w)
            && let Some((line, letters)) = line.zip(letters.as_ref())
        {
            let (mut rows, h) = rows_in_cells(index, line, letters, &look, width);
            rows.iter_mut().for_each(|row| row.move_by(0, above));
            return (rows, above + h + below);
        }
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
        let whole = 0..letters.as_ref().map_or(0, |letters| letters.text.len());
        let width = self.wrap_w.map(|width| (width - look.indent).max(1) as f32);
        let ranges = match letters.as_ref().zip(width) {
            Some((letters, width)) => letters.wrap(whole, width, hangs),
            None => vec![(whole, true)],
        };
        let align = match line.map(|line| line.align) {
            Some(Align::Center) => 0.5,
            Some(Align::End) => 1.0,
            // Letters are never moved apart, so with two straight sides only the first one is.
            None | Some(Align::Start | Align::Both) => 0.0,
        };
        let mut y = above;
        let rows = ranges.into_iter().enumerate().map(|(at, (range, is_last))| {
            let aligned = letters.as_ref().zip(width);
            let aligned = aligned.map_or(0, |(it, width)| it.space_before(&range, width, align));
            let left = look.indent + aligned - if at == 0 { px(hangs) } else { 0 };
            let row_h = look.row_with(letters.as_ref().map_or(0.0, |it| it.picture_h(&range)));
            let rect = Rect::new(left, y, 0, row_h);
            y += row_h;
            DocumentRow {
                line: index,
                letters: letters.clone(),
                range,
                rect,
                words_h: look.row_h,
                is_last,
                font: look.font,
                cell: None,
            }
        });
        let rows = rows.collect();
        (rows, y + below)
    }

    /// The rows from a place on, where they are on the screen, down to the one below it. The first is the one
    /// above that place. With them come those of lines that are gone.
    pub fn rows_from(
        &self,
        place: DocumentPlace,
        view: Rect,
    ) -> (Vec<DocumentRow>, Vec<DocumentRow>) {
        let (mut rows, mut gone) = (Vec::new(), Vec::new());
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
                row.move_by(view.x, y);
                if row.cell.is_none() {
                    row.rect.w = (view.right() - row.rect.x).max(0);
                }
            }
            rows.append(&mut of_line);
            let top = y + if line == 0 { self.pad } else { 0 };
            gone.extend(self.gone_rows(line, view, top));
            y += h;
            if line + 1 == self.seen.total {
                let below = self.gone_below(line);
                gone.extend(self.gone_rows(line + 1, view, y - self.pad - below));
            }
        }
        gone.retain(|row| row.rect.bottom() > view.y && row.rect.y < view.bottom());
        (rows, gone)
    }

    fn height(&self, line: usize) -> i32 {
        // Nothing wraps, so nothing has to be measured.
        if self.wrap_w.is_none() {
            let look = LineLook::of(LineKind::Plain, self.look, self.theme);
            let ends = i32::from(line == 0) + i32::from(line + 1 == self.total);
            return look.row_h + self.gone_h(line) + self.gone_below(line) + ends * self.pad;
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

    /// Moves as little as possible so that a row of a line shows. A place far away ends in the middle, and after a
    /// jump also one close to an edge.
    pub fn showing(
        &self,
        place: DocumentPlace,
        spot: Spot,
        view_h: i32,
        is_jump: bool,
    ) -> DocumentPlace {
        let line = spot.line.min(self.total.saturating_sub(1));
        let (rows, _) = self.rows(line);
        let row = row_of(&rows, spot.letter).map_or(Rect::default(), |at| rows[at].words());
        let least_h = LineLook::of(LineKind::Plain, self.look, self.theme).row_h;
        let is_far = line.abs_diff(place.line) as i64 * i64::from(least_h) > i64::from(view_h) * 2;
        let in_middle = || {
            let middle = self.height(line) - row.y - row.h / 2;
            self.ending_with(line, view_h, view_h / 2 - middle)
        };
        if is_far {
            return in_middle();
        }
        if line < place.line || line == place.line && row.y < place.above {
            if is_jump {
                return in_middle();
            }
            let above = if line == 0 && row.y <= self.pad { 0 } else { row.y };
            return DocumentPlace { line, above, ..place };
        }
        let top: i32 = (place.line..line).map(|line| self.height(line)).sum::<i32>() - place.above;
        let hidden = top + row.bottom() - view_h;
        if is_jump && hidden > -view_h / 3 {
            in_middle()
        } else if hidden <= 0 {
            place
        } else {
            self.settled(DocumentPlace { above: place.above + hidden, ..place })
        }
    }
}

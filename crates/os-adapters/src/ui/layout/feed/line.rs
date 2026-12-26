//! The boxes in one row of a `Feed`, in two lines or in one.

use os_core::tr;
use os_core::ui::FeedRow;
use os_look::Theme;

use crate::ui::font::text_width;
use crate::ui::rect::{Rect, centered, px};

/// Between the parts of a row.
const GAP: i32 = 8;
/// The title of a wide row gets this share of it, within limits.
const TITLE_SHARE: f32 = 0.22;
const TITLE_W: (f32, f32) = (150.0, 230.0);
/// The least room for the notes of wide rows, so that the icons before them are in one column.
const NOTE_W: f32 = 56.0;
/// A suggestion that would be narrower than this is left out.
const LEAST_HINT: i32 = 56;

/// From the start of an icon to the next one.
pub fn icon_step(theme: &Theme) -> i32 {
    px(theme.feed_icon()) + 6
}

pub fn least_note(theme: &Theme) -> i32 {
    px(theme.text_size(NOTE_W))
}

/// The boxes in one row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FeedLine {
    /// Counts from the start of the whole list.
    pub index: usize,
    /// The position in the rows that the feed has. `None` for one that is still missing.
    pub known: Option<usize>,
    pub rect: Rect,
    /// The space before the text. A click on it marks the row.
    pub sign: Rect,
    pub title: Rect,
    /// For the line and its start.
    pub words: Rect,
    pub hint: Option<Rect>,
    /// The key that accepts the suggestion in the chosen row. It is beside it, so that nothing moves
    /// below the mouse when a row is chosen.
    pub key: Option<Rect>,
    pub icons: Rect,
    pub note: Rect,
}

impl FeedLine {
    /// Two lines: the title with its icons and the note, and below it what it is about.
    pub fn narrow(mut self, row: &FeedRow, is_selected: bool, theme: &Theme) -> Self {
        let line_h = px(theme.line_h);
        let top = self.rect.y + centered(self.rect.h, line_h * 2);
        let first = self.inside(Rect { y: top, h: line_h, ..self.rect }, theme);
        let second = Rect { y: top + line_h, ..first };
        let note_w = text_width(theme.small, &row.note).min(first.w / 2);
        self.end_of(first, row, note_w, theme);
        self.title = Rect::new(first.x, first.y, self.icons.x - gap(row) - first.x, first.h);
        self.words = second;
        self.add_hint(row, is_selected, second, second.right(), theme);
        self
    }

    /// Everything in one line, with titles and notes in columns.
    pub fn wide(mut self, row: &FeedRow, is_selected: bool, note_w: i32, theme: &Theme) -> Self {
        let line = self.inside(self.rect, theme);
        self.end_of(line, row, note_w.min(line.w / 3), theme);
        let title_w = px(line.w as f32 * TITLE_SHARE)
            .clamp(px(theme.text_size(TITLE_W.0)), px(theme.text_size(TITLE_W.1)));
        self.title = Rect { w: title_w, ..line };
        let x = self.title.right() + GAP * 2;
        let right = self.icons.x - GAP;
        self.words = Rect::new(x, line.y, right - x, line.h);
        self.add_hint(row, is_selected, self.words, right, theme);
        self
    }

    /// The space for the text, after the sign.
    fn inside(&mut self, line: Rect, theme: &Theme) -> Rect {
        let pad = px(theme.feed_pad());
        let sign_w = px(theme.check) + pad * 2;
        self.sign = Rect { w: sign_w.min(self.rect.w), ..self.rect };
        let x = self.sign.right();
        Rect::new(x, line.y, line.right() - pad.max(GAP) - x, line.h)
    }

    /// The note, and the icons before it. The other texts make room for them.
    fn end_of(&mut self, line: Rect, row: &FeedRow, note_w: i32, theme: &Theme) {
        self.note = Rect::new(line.right() - note_w, line.y, note_w, line.h);
        let count = row.icons.len().min(line.w as usize) as i32;
        let icons_w =
            if count > 0 { (count - 1) * icon_step(theme) + px(theme.feed_icon()) } else { 0 };
        let right = if note_w > 0 { self.note.x - GAP } else { self.note.x };
        self.icons = Rect::new(right - icons_w, line.y, icons_w, line.h);
    }

    /// At the right end of the words, which get less room. Without room for a few letters there is no
    /// suggestion, and without room beside it there is no key.
    fn add_hint(
        &mut self,
        row: &FeedRow,
        is_selected: bool,
        line: Rect,
        right: i32,
        theme: &Theme,
    ) {
        if row.hint.is_empty() {
            return;
        }
        let (wanted, most) = (px(theme.feed_hint_w(&row.hint).ceil()), line.w / 2);
        if most < wanted.min(LEAST_HINT) {
            return;
        }
        let w = wanted.min(most);
        let h = px(theme.feed_hint_h()).min(line.h + 2);
        let hint = Rect::new(right - w, line.y + centered(line.h, h), w, h);
        let (key_w, key_h) = (px(theme.key_w(tr("key|Tab"))), px(theme.key_h()).min(h));
        let key = Rect::new(hint.x - 6 - key_w, line.y + centered(line.h, key_h), key_w, key_h);
        self.key = (is_selected && w + key_w <= most).then_some(key);
        self.words.w = (self.key.unwrap_or(hint).x - GAP - self.words.x).max(0);
        self.hint = Some(hint);
    }

    /// Where the sign itself is: beside the first line.
    pub fn check(&self, theme: &Theme) -> Rect {
        let size = px(theme.check);
        let pad = px(theme.feed_pad());
        Rect::new(self.sign.x + pad, self.title.y + centered(self.title.h, size), size, size)
    }
}

/// Between the title and the icons.
fn gap(row: &FeedRow) -> i32 {
    if row.icons.is_empty() && row.note.is_empty() { 0 } else { GAP }
}

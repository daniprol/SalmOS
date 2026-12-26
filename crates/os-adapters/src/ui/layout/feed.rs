//! The rows of a `Feed`. A long list has only a few of them, so everything here starts from the rows
//! that show, and nothing looks at the whole list.

mod line;

use std::ops::Range;

use os_core::UiNode;
use os_core::ui::FeedRow;
use os_look::Theme;

pub use self::line::FeedLine;
use self::line::{icon_step, least_note};
use super::rows::list_edge;
use super::scroll::ScrollArea;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, px};

/// With this width, everything about a row is in one line.
pub const WIDE: i32 = 620;
/// The most pixels that all rows together can have.
const MOST_PIXELS: i32 = i32::MAX / 4;
/// Where a feed is scrolled to. It is a row and not a number of pixels, so that the same row stays at the
/// top when the rows get another height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FeedPlace {
    /// The first row that shows, and how much of it is above the edge.
    pub row: usize,
    pub above: i32,
    /// A row that has to be visible, such as one that was just chosen.
    pub show: Option<usize>,
}

/// What is under the mouse in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedSpot {
    Row,
    /// The box for marking, at the start.
    Sign,
    Hint,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FeedPart {
    /// Where the rows show. Those at the edge can be partly outside of it.
    pub view: Rect,
    pub is_wide: bool,
    pub row_h: i32,
    /// The space above the first row and below the last one, which scrolls with them.
    pad: i32,
    /// How many rows the whole list has.
    pub total: usize,
    /// The rows that show at least partly.
    pub lines: Vec<FeedLine>,
    /// From the start of an icon to the next one.
    pub icon_step: i32,
    pub scroll: Option<ScrollArea>,
}

/// The length of the whole list. It has at least the rows that are there.
pub fn feed_total(first: usize, rows: &[FeedRow], total: usize) -> usize {
    total.max(first.saturating_add(rows.len()))
}

impl FeedPart {
    /// `is_on_page` without a box, from edge to edge of a window.
    pub fn new(
        field: Rect,
        node: &UiNode,
        place: FeedPlace,
        is_on_page: bool,
        theme: &Theme,
    ) -> Self {
        let (side, edge, pad) = if is_on_page {
            let room = theme.rows_room(false);
            let edge = if theme.is_classic() { px(room.above).min(2) } else { 0 };
            (px(room.side), edge, px(room.above) - edge)
        } else {
            (list_edge(theme), list_edge(theme), 0)
        };
        let (first, rows, total, selected) = match node {
            UiNode::Feed { first, rows, total, selected_index, .. } => {
                (*first, rows.as_slice(), feed_total(*first, rows, *total), *selected_index)
            }
            _ => (0, &[][..], 0, None),
        };
        let mut view =
            Rect::new(field.x + side, field.y + edge, field.w - side * 2, field.h - edge * 2);
        let is_wide = view.w >= px(WIDE as f32 * theme.sizes.text.max(1.0));
        let row_h = px(theme.feed_row_h(is_wide)).max(1);
        let total = total.min((MOST_PIXELS / row_h) as usize);
        let (icon_step, lines, scroll) = (icon_step(theme), Vec::new(), None);
        let mut part = FeedPart { view, is_wide, row_h, pad, total, lines, icon_step, scroll };
        let content_h = part.content_h();
        let mut offset = 0;
        if content_h > view.h {
            let bar = ScrollArea::bar_at_edge(field, edge.min(2), theme);
            view.w = (bar.x - view.x).max(0);
            let wanted = part.offset_at(place);
            let area = ScrollArea::new(field, bar, content_h, view.h, wanted, theme);
            offset = area.offset;
            (part.view, part.scroll) = (view, Some(area));
        }
        let row_at = |index: usize| {
            let y = view.y + part.pad + index as i32 * row_h - offset;
            (index, Rect::new(view.x, y, view.w, row_h))
        };
        let shown: Vec<_> = part.rows_at(offset).map(row_at).collect();
        let known = |index: usize| index.checked_sub(first).filter(|at| *at < rows.len());
        let row_of = |index: usize| known(index).map(|at| &rows[at]);
        let notes = shown.iter().filter_map(|(index, _)| row_of(*index));
        let note_w = notes.map(|row| text_width(theme.small, &row.note)).max().unwrap_or(0);
        let lines = shown.iter().map(|(index, rect)| {
            let line = FeedLine {
                index: *index,
                known: known(*index),
                rect: *rect,
                ..FeedLine::default()
            };
            let is_selected = selected == Some(*index);
            let empty = FeedRow::default();
            let row = row_of(*index).unwrap_or(&empty);
            if is_wide {
                line.wide(row, is_selected, note_w.max(least_note(theme)), theme)
            } else {
                line.narrow(row, is_selected, theme)
            }
        });
        part.lines = lines.collect();
        part
    }

    fn content_h(&self) -> i32 {
        self.total as i32 * self.row_h + self.pad * 2
    }

    fn max(&self) -> i32 {
        (self.content_h() - self.view.h).max(0)
    }

    /// The rows that show at least partly when the list is moved up by `offset` pixels.
    pub fn rows_at(&self, offset: i32) -> Range<usize> {
        if self.view.w == 0 || self.view.h == 0 {
            return 0..0;
        }
        let top = (offset - self.pad).max(0);
        let bottom = offset + self.view.h - self.pad;
        let end = (bottom.max(0) as usize).div_ceil(self.row_h as usize).min(self.total);
        ((top / self.row_h) as usize).min(end)..end
    }

    /// How many pixels the list is moved up at this place.
    pub fn offset_at(&self, place: FeedPlace) -> i32 {
        let top_of = |row: usize| row.min(self.total) as i32 * self.row_h;
        let mut offset = top_of(place.row) + place.above.clamp(0, self.row_h - 1);
        if let Some(show) = place.show.filter(|show| *show < self.total) {
            let least = top_of(show) + self.row_h + self.pad * 2 - self.view.h;
            offset = offset.max(least).min(top_of(show));
        }
        offset.clamp(0, self.max())
    }

    /// The place that is `offset` pixels below the start.
    pub fn place_at(&self, offset: i32) -> FeedPlace {
        let offset = offset.clamp(0, self.max());
        let row = (offset / self.row_h) as usize;
        FeedPlace { row, above: offset % self.row_h, show: None }
    }

    /// How many rows fit.
    pub fn page(&self) -> usize {
        (self.view.h / self.row_h).max(1) as usize
    }

    /// The row and the part of it at a point of the screen.
    pub fn at(&self, x: i32, y: i32) -> Option<(usize, FeedSpot)> {
        if !self.view.contains(x, y) {
            return None;
        }
        let line = self.lines.iter().find(|line| line.rect.contains(x, y))?;
        let spot = if line.hint.is_some_and(|hint| hint.contains(x, y)) {
            FeedSpot::Hint
        } else if line.known.is_some() && line.sign.contains(x, y) {
            FeedSpot::Sign
        } else {
            FeedSpot::Row
        };
        Some((line.index, spot))
    }
}

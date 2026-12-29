//! A document on the screen: which of its lines show and where. It can have a million lines, so
//! everything starts from the first line that shows, and nothing looks at all of them.

mod caret;
mod large;
mod letters;
mod look;
mod page_table;
mod paper;
mod row;
mod sheet;

use std::collections::BTreeMap;
use std::ops::Range;

use os_core::{DocumentLook, LineKind, Seen, Selection, UiNode};
use os_look::Theme;

use self::caret::row_of;
pub use self::letters::{Letters, PICTURE, PictureSize};
pub use self::look::after_number;
use self::look::{LineLook, page_width};
pub(in crate::ui) use self::paper::Paper;
pub use self::row::DocumentRow;
pub use self::sheet::{CELL_MARGIN, CellText, HANDLE, LEAST_W, Sheet, column_count, line_count};
use super::flush::{page_margin, page_top};
use super::rows::list_edge;
use super::scroll::ScrollArea;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::Caret;

/// The most pixels that a scroll bar can count.
const MOST_PIXELS: usize = (i32::MAX / 4) as usize;
/// Beside a page at least. The signs of a title hang there while somebody writes in it.
const BESIDE_PAGE: f32 = 36.0;
/// Of a picture on the screen: about as much as a sheet of paper has.
const PICTURE_H: f32 = 930.0;
/// Before and after the numbers of the lines.
const AROUND_NUMBER: f32 = 14.0;

/// Where a document is scrolled to. It is a line and not a number of pixels, because nobody knows how high all
/// the lines above are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocumentPlace {
    /// The first line that shows.
    pub line: usize,
    /// How much of it is above the edge. After the wheel this can be less than nothing, or more than the line
    /// has, until the layout has found the line that it leads to.
    pub above: i32,
    /// How far the lines are moved to the left.
    pub across: i32,
}

/// What this screen knows about a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DocumentView {
    pub place: DocumentPlace,
    pub selection: Selection,
    /// Scrolls to the caret. Not after the wheel.
    pub shows_caret: bool,
    /// The app has just brought the person here, so they see what is around it too.
    pub is_jump: bool,
}

/// The same, with what the person does in it now.
#[derive(Debug, Clone, Copy, Default)]
pub struct DocumentState<'v> {
    pub view: DocumentView,
    pub is_focused: bool,
    /// What the person types into a cell of a table.
    pub typed: Option<(&'v str, Caret)>,
    /// The columns of a table that the person made wider or narrower, in pixels.
    pub widths: Option<&'v BTreeMap<usize, i32>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DocumentPart {
    pub look: DocumentLook,
    /// The numbers of the lines. It has no width on a page.
    pub numbers: Rect,
    /// Where the text shows.
    pub view: Rect,
    /// Those of the lines that show, and of one line above and one below them, for the arrow keys.
    pub rows: Vec<DocumentRow>,
    /// The lines of an older version that are gone, between those rows. Nobody can write in them.
    pub gone: Vec<DocumentRow>,
    /// Only with the keyboard in it. In a table it is the whole cell.
    pub caret: Option<Rect>,
    pub selection: Selection,
    /// Where it is scrolled to now.
    pub place: DocumentPlace,
    pub scroll: Option<ScrollArea>,
    /// The height of a plain row.
    pub row_h: i32,
    pub total: usize,
    /// The lines that are here. The others are still in the OS.
    pub known: Range<usize>,
    /// Only for the look of a table.
    pub sheet: Option<Box<Sheet>>,
}

impl DocumentPart {
    /// `is_on_page` without a box, from edge to edge of a window.
    pub fn new(
        field: Rect,
        node: &UiNode,
        state: DocumentState,
        is_on_page: bool,
        theme: &Theme,
    ) -> Self {
        let empty = Seen::default();
        let view = state.view;
        let (look, seen) = match node {
            UiNode::Document { look, seen, .. } => (*look, seen.as_deref().unwrap_or(&empty)),
            _ => (DocumentLook::Code, &empty),
        };
        let total = line_count(seen, look);
        let edge = if is_on_page { 0 } else { list_edge(theme) };
        let inside = field.inset(edge);
        let bar = ScrollArea::bar_at_edge(field, edge.min(2), theme);
        let room = Rect { w: (bar.x - inside.x).max(0), ..inside };
        let row_h = LineLook::of(LineKind::Plain, look, theme).row_h;
        let Areas { numbers, text, wrap_w, pad } = areas(look, room, total, row_h, theme);
        let written = state.is_focused.then_some(view.selection.to.line);
        let paper = Paper {
            seen,
            total,
            look,
            theme,
            written,
            wrap_w,
            pad,
            is_print: false,
            most_h: PICTURE_H,
        };
        let (mut place, is_at_end) = start_place(&paper, view, text);
        let (mut rows, mut gone) = (Vec::new(), Vec::new());
        let mut sheet = None;
        if look == DocumentLook::Table {
            let heads = Rect { y: text.y - row_h, h: row_h, ..text };
            let mut it = Sheet::new(seen, &mut place, &state, (heads, text), theme);
            rows = it.rows(seen, place, text, row_h, theme);
            sheet = Some(Box::new(it));
        } else if total > 0 && text.h > 0 {
            (rows, gone) = paper.rows_from(place, text);
        }
        let clip = if look == DocumentLook::Page { room } else { text };
        let mut part = DocumentPart {
            look,
            numbers,
            view: clip,
            rows,
            gone,
            caret: None,
            selection: view.selection,
            place,
            scroll: None,
            row_h,
            total,
            known: seen.first..seen.first + seen.lines.len(),
            sheet,
        };
        part.scroll = part.scroll_area(field, bar, pad, is_at_end, theme);
        if look == DocumentLook::Table {
            part.caret = part.caret_cell().filter(|_| state.is_focused);
            if let Some((cell, sheet)) = part.caret_cell().zip(part.sheet.as_mut()) {
                sheet.type_in(cell, &state, text, row_h, theme);
            }
            return part;
        }
        part.move_across(view.shows_caret);
        part.caret = part.caret_rect().filter(|_| state.is_focused);
        part
    }

    /// The bar counts all lines as rows of the same height. On a page that is a guess, but the ends are right.
    fn scroll_area(
        &self,
        field: Rect,
        bar: Rect,
        pad: i32,
        is_at_end: bool,
        theme: &Theme,
    ) -> Option<ScrollArea> {
        let row_h = self.row_h as usize;
        let content = self.total.saturating_mul(row_h).min(MOST_PIXELS) as i32 + pad * 2;
        let content =
            if is_at_end { content.max(self.view.h) } else { content.max(self.view.h + 1) };
        let max = (content - self.view.h).max(0);
        let offset = self.place.line.saturating_mul(row_h).min(MOST_PIXELS) as i32;
        let offset = offset + self.place.above.min(self.row_h - 1);
        let is_at_start = self.place.line == 0 && self.place.above == 0;
        if is_at_start && is_at_end {
            return None;
        }
        let offset = match (is_at_start, is_at_end) {
            (true, _) => 0,
            (_, true) => max,
            _ => offset.clamp(1, (max - 1).max(1)),
        };
        Some(ScrollArea::new(field, bar, content, self.view.h, offset, theme))
    }

    /// Where the mouse wheel or the scroll bar leads.
    pub fn place_at(&self, offset: i32) -> DocumentPlace {
        let Some(area) = &self.scroll else { return self.place };
        let by = offset - area.offset;
        if offset <= 0 {
            return DocumentPlace { line: 0, above: 0, ..self.place };
        }
        // A short way is exact, also where lines have different heights.
        if by.abs() <= self.view.h {
            return DocumentPlace { above: self.place.above + by, ..self.place };
        }
        if offset >= area.max {
            return DocumentPlace {
                line: self.total.saturating_sub(1),
                above: i32::MAX / 2,
                ..self.place
            };
        }
        let line = (offset / self.row_h) as usize;
        DocumentPlace { line, above: offset % self.row_h, ..self.place }
    }

    /// The lines that show at least partly.
    pub fn lines(&self) -> Range<usize> {
        let is_shown =
            |row: &&DocumentRow| row.rect.bottom() > self.view.y && row.rect.y < self.view.bottom();
        let mut shown = self.rows.iter().filter(is_shown);
        let first = shown.next();
        match (first, shown.next_back().or(first)) {
            (Some(first), Some(last)) => first.line..last.line + 1,
            _ => 0..0,
        }
    }

    /// How many rows the keys for a page go up or down.
    pub fn page(&self) -> usize {
        (self.view.h / self.row_h - 1).max(1) as usize
    }
}

/// Where the numbers of the lines and the text go in a document.
struct Areas {
    /// No width on a page.
    numbers: Rect,
    text: Rect,
    /// How wide the lines of a page are. The others don't wrap.
    wrap_w: Option<i32>,
    /// The space above the first line and below the last.
    pad: i32,
}

fn areas(look: DocumentLook, room: Rect, total: usize, row_h: i32, theme: &Theme) -> Areas {
    match look {
        DocumentLook::Code => {
            let digits = total.max(100).to_string();
            let w = text_width(theme.mono, &digits) + px(AROUND_NUMBER * 2.0);
            let numbers = Rect { w: w.min(room.w / 3), ..room };
            let text = Rect::new(numbers.right(), room.y, room.w - numbers.w, room.h);
            Areas { numbers, text, wrap_w: None, pad: px(theme.gap / 2.0) }
        }
        DocumentLook::Page => {
            // A small page, such as a contract beside a letter, needs its room for the text.
            let beside = page_margin(theme).max(px(theme.space(BESIDE_PAGE))).min(room.w / 10);
            let w = page_width(room.w - beside * 2, theme).max(0);
            let text = Rect::new(room.x + (room.w - w) / 2, room.y, w, room.h);
            let numbers = Rect { w: 0, ..room };
            Areas { numbers, text, wrap_w: Some(w), pad: (page_top(theme) + row_h).min(room.h / 8) }
        }
        DocumentLook::Table => {
            let digits = total.max(100).to_string();
            let w = text_width(theme.small, &digits) + px(AROUND_NUMBER);
            let numbers = Rect { w: w.min(room.w / 3), ..room };
            let below = Rect { y: room.y + row_h, h: (room.h - row_h).max(0), ..numbers };
            let cells = Rect { x: numbers.right(), w: room.w - numbers.w, ..below };
            Areas { numbers: below, text: cells, wrap_w: None, pad: 0 }
        }
    }
}

/// Where a document starts to show: where it was scrolled to, moved to show the caret, and never
/// past the end. Also whether its end shows.
fn start_place(paper: &Paper, view: DocumentView, text: Rect) -> (DocumentPlace, bool) {
    if paper.total == 0 || text.h <= 0 {
        return (DocumentPlace::default(), true);
    }
    let end = paper.ending_with(paper.total - 1, text.h, 0);
    let mut place = paper.settled(view.place);
    if view.shows_caret {
        place = paper.showing(place, view.selection.to, text.h, view.is_jump);
    }
    let is_at_end = (place.line, place.above) >= (end.line, end.above);
    if is_at_end {
        (place.line, place.above) = (end.line, end.above);
    }
    (place, is_at_end)
}

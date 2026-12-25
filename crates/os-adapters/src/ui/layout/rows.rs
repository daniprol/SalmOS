//! The rows of lists and tables, the pages of tabs and the options of a radio group.

use os_core::Theme;
use os_core::theme::Bevel;

use super::scroll::ScrollArea;
use super::size::{row_height, tab_height};
use crate::ui::font::{Face, text_width};
use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;

#[derive(Debug, Clone, PartialEq)]
pub struct RowsPart {
    /// Where the rows show. Rows at the edge can be partly outside of it.
    pub view: Rect,
    /// The heading of a table. Empty for lists.
    pub header: Rect,
    /// The left edge and width of each column. A list has one.
    pub columns: Vec<(i32, i32)>,
    /// The rows that show at least partly, with their index.
    pub rows: Vec<(usize, Rect)>,
    pub scroll: Option<ScrollArea>,
}

pub fn list_rows(rect: Rect, count: usize, offset: i32, theme: &Theme) -> RowsPart {
    let inside = rect.inset(2);
    let (rows, scroll, view) = visible_rows(rect, inside, count, offset, theme);
    RowsPart { header: Rect::default(), columns: vec![(view.x, view.w)], view, rows, scroll }
}

pub fn table_rows(
    rect: Rect,
    headers: &[String],
    rows: &[Vec<String>],
    offset: i32,
    theme: &Theme,
) -> RowsPart {
    let header_h = row_height(theme) + 3;
    let inside = rect.inset(2);
    let body = Rect::new(inside.x, inside.y + header_h, inside.w, inside.h - header_h);
    let (visible, scroll, view) = visible_rows(rect, body, rows.len(), offset, theme);
    let header = Rect { h: header_h.min(inside.h), y: inside.y, ..view };
    let columns = columns(headers, rows, view, theme);
    RowsPart { view, header, columns, rows: visible, scroll }
}

/// The rows that fall inside `body`, a scroll bar when they don't all fit, and what is left of
/// `body` beside that bar.
fn visible_rows(
    field: Rect,
    body: Rect,
    count: usize,
    offset: i32,
    theme: &Theme,
) -> (Vec<(usize, Rect)>, Option<ScrollArea>, Rect) {
    let row_h = row_height(theme);
    let fitting = body.h / row_h;
    let content_h = count as i32 * row_h;
    let mut view = body;
    let mut scroll = None;
    if count as i32 > fitting {
        let bar = ScrollArea::bar_in_field(field, theme);
        view = Rect::new(body.x, body.y, body.w - bar.w, body.h);
        // Whole rows only, so that the last one can be scrolled fully into view.
        let visible_h = fitting * row_h;
        scroll = Some(ScrollArea::new(field, bar, content_h, visible_h, offset, theme));
    }
    let offset = scroll.as_ref().map_or(0, |scroll| scroll.offset);
    let first = offset / row_h;
    let last = (offset + body.h + row_h - 1) / row_h;
    let rows = (first..last.min(count as i32))
        .map(|index| {
            let y = body.y + index * row_h - offset;
            (index as usize, Rect::new(view.x, y, view.w, row_h))
        })
        .collect();
    (rows, scroll, view)
}

/// Every column is as wide as its longest text, and the widest one also gets the rest. When that
/// is too much, wide columns are cut to an equal share.
fn columns(headers: &[String], rows: &[Vec<String>], view: Rect, theme: &Theme) -> Vec<(i32, i32)> {
    let face = Face::from(theme.body_font);
    let count = rows.iter().map(Vec::len).max().unwrap_or(0).max(headers.len());
    let mut widths = vec![0; count];
    for row in std::iter::once(headers).chain(rows.iter().map(Vec::as_slice)) {
        for (width, text) in widths.iter_mut().zip(row) {
            *width = (*width).max(text_width(face, text) + 10);
        }
    }
    if widths.iter().sum::<i32>() > view.w {
        let share = view.w / count as i32;
        let narrow: Vec<_> = widths.iter().copied().filter(|width| *width <= share).collect();
        let others = (count - narrow.len()).max(1) as i32;
        let rest = (view.w - narrow.iter().sum::<i32>()) / others;
        widths.iter_mut().filter(|width| **width > share).for_each(|width| *width = rest);
    }
    let spare = view.w - widths.iter().sum::<i32>();
    // The first one of several that are equally wide.
    if let Some(widest) = widths.iter_mut().rev().max_by_key(|width| **width) {
        *widest += spare;
    }
    let mut x = view.x;
    widths
        .into_iter()
        .map(|width| {
            x += width;
            (x - width, width)
        })
        .collect()
}

/// One box per tab.
pub fn tab_boxes(rect: Rect, labels: &[String], theme: &Theme) -> Vec<Rect> {
    let between = match theme.bevel {
        _ if is_smooth(theme) => 0,
        Bevel::Flat => 1,
        Bevel::Drop => 2,
        Bevel::Thick | Bevel::Boxed => 0,
    };
    let mut x = rect.x + 2;
    labels
        .iter()
        .map(|label| {
            let w = text_width(theme.control_font.into(), label) + 12;
            x += w + between;
            Rect::new(x - w - between, rect.y, w, tab_height(theme))
        })
        .collect()
}

pub fn radio_boxes(rect: Rect, count: usize) -> Vec<Rect> {
    (0..count as i32).map(|index| Rect::new(rect.x, rect.y + index * 14, rect.w, 14)).collect()
}

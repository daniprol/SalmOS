//! The rows of lists and tables, the labels of tabs and the options of a radio group.

use os_core::theme::Bevel;
use os_core::{Theme, UiNode};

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
    /// The left edge and width of each column, after the picture. A list has one.
    pub columns: Vec<(i32, i32)>,
    /// The last column is for numbers, which end at the same place.
    pub last_is_right: bool,
    /// The rows that show at least partly, with their index.
    pub rows: Vec<(usize, Rect)>,
    pub scroll: Option<ScrollArea>,
}

/// Above and below the rows on the page of a window.
pub const ROWS_MARGIN: i32 = 3;
/// The space for the picture of a row.
const PICTURE_W: i32 = 16;
/// Beside the text of a cell, on both sides together.
const CELL_MARGIN: i32 = 10;

/// On the page of a window, rows are a little higher than in a box.
pub fn page_row_height(theme: &Theme) -> i32 {
    row_height(theme) + if is_smooth(theme) { 3 } else { 2 }
}

/// On the page of a window. With a picture in every row there is no doubt what the columns are, so
/// they have no headers.
pub fn header_height(has_icons: bool, theme: &Theme) -> i32 {
    if has_icons { 0 } else { row_height(theme) + 5 }
}

pub fn list_rows(rect: Rect, count: usize, offset: i32, theme: &Theme) -> RowsPart {
    let bar = ScrollArea::bar_at_edge(rect, 2, theme);
    let seen = visible_rows((rect, bar), rect.inset(2), count, offset, row_height(theme), theme);
    one_column(seen)
}

/// A list without a box.
pub fn list_page(rect: Rect, count: usize, offset: i32, theme: &Theme) -> RowsPart {
    let bar = ScrollArea::bar_at_edge(rect, 0, theme);
    let body = below(rect, ROWS_MARGIN);
    one_column(visible_rows((rect, bar), body, count, offset, page_row_height(theme), theme))
}

fn one_column((rows, scroll, view): Seen) -> RowsPart {
    let columns = vec![(view.x, view.w)];
    RowsPart { header: Rect::default(), columns, last_is_right: false, view, rows, scroll }
}

fn below(rect: Rect, by: i32) -> Rect {
    Rect::new(rect.x, rect.y + by, rect.w, rect.h - by)
}

pub fn table_rows(rect: Rect, table: &UiNode, offset: i32, theme: &Theme) -> RowsPart {
    let bar = ScrollArea::bar_at_edge(rect, 2, theme);
    let header_h = row_height(theme) + 3;
    let inside = rect.inset(2);
    let count = rows_of(table).len();
    let body = below(inside, header_h);
    let seen = visible_rows((rect, bar), body, count, offset, row_height(theme), theme);
    with_columns(table, Rect { h: header_h.min(inside.h), ..inside }, seen, theme)
}

/// A table without a box.
pub fn table_page(rect: Rect, table: &UiNode, offset: i32, theme: &Theme) -> RowsPart {
    let bar = ScrollArea::bar_at_edge(rect, 0, theme);
    let has_icons = matches!(table, UiNode::Table { icons, .. } if !icons.is_empty());
    let header_h = header_height(has_icons, theme);
    let count = rows_of(table).len();
    let body = below(rect, header_h + ROWS_MARGIN);
    let seen = visible_rows((rect, bar), body, count, offset, page_row_height(theme), theme);
    with_columns(table, Rect { h: header_h.min(rect.h), ..rect }, seen, theme)
}

fn rows_of(table: &UiNode) -> &[Vec<String>] {
    if let UiNode::Table { rows, .. } = table { rows } else { &[] }
}

fn with_columns(
    table: &UiNode,
    header: Rect,
    (rows, scroll, view): Seen,
    theme: &Theme,
) -> RowsPart {
    let UiNode::Table { headers, rows: cells, icons, .. } = table else {
        return one_column((rows, scroll, view));
    };
    let has_icons = !icons.is_empty();
    let header = Rect { x: view.x, w: view.w, ..header };
    let columns = columns(headers, cells, has_icons, view, theme);
    let last_is_right = columns.len() > 1 && (has_icons || has_numbers(cells, columns.len() - 1));
    RowsPart { view, header, columns, last_is_right, rows, scroll }
}

/// True when every cell of a column that is not empty is a number.
fn has_numbers(rows: &[Vec<String>], column: usize) -> bool {
    let mut cells = rows.iter().filter_map(|row| row.get(column)).filter(|cell| !cell.is_empty());
    let is_number = |cell: &String| cell.trim_end_matches('%').parse::<f64>().is_ok();
    cells.clone().next().is_some() && cells.all(is_number)
}

/// The rows that show, the scroll bar when there is one, and where the rows show.
type Seen = (Vec<(usize, Rect)>, Option<ScrollArea>, Rect);

/// The rows that fall inside `body`, a scroll bar when they don't all fit, and what is left of
/// `body` beside that bar.
fn visible_rows(
    (field, bar): (Rect, Rect),
    body: Rect,
    count: usize,
    offset: i32,
    row_h: i32,
    theme: &Theme,
) -> Seen {
    let fitting = body.h / row_h;
    let content_h = count as i32 * row_h;
    let mut view = body;
    let mut scroll = None;
    if count as i32 > fitting {
        view = Rect::new(body.x, body.y, bar.x - body.x, body.h);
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

/// Every column is as wide as its longest text. The rest goes to the widest one, or to the names
/// beside the pictures. When there is not enough, wide columns are cut to an equal share.
fn columns(
    headers: &[String],
    rows: &[Vec<String>],
    has_icons: bool,
    view: Rect,
    theme: &Theme,
) -> Vec<(i32, i32)> {
    let face = Face::from(theme.body_font);
    let count = rows.iter().map(Vec::len).max().unwrap_or(0).max(headers.len());
    let mut widths = vec![0; count];
    for row in std::iter::once(headers).chain(rows.iter().map(Vec::as_slice)) {
        for (width, text) in widths.iter_mut().zip(row) {
            *width = (*width).max(text_width(face, text) + CELL_MARGIN);
        }
    }
    let picture_w = if has_icons { PICTURE_W } else { 0 };
    let room = view.w - picture_w;
    if widths.iter().sum::<i32>() > room {
        let share = room / count as i32;
        let narrow: Vec<_> = widths.iter().copied().filter(|width| *width <= share).collect();
        let others = (count - narrow.len()).max(1) as i32;
        let rest = (room - narrow.iter().sum::<i32>()) / others;
        widths.iter_mut().filter(|width| **width > share).for_each(|width| *width = rest);
    }
    let spare = room - widths.iter().sum::<i32>();
    let growing = if has_icons {
        widths.first_mut()
    } else {
        // The first one of several that are equally wide.
        widths.iter_mut().rev().max_by_key(|width| **width)
    };
    if let Some(width) = growing {
        *width += spare;
    }
    let mut x = view.x + picture_w;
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

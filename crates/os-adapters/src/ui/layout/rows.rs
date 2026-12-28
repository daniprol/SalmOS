//! The rows of lists and tables, and the options of a radio group.

use os_core::UiNode;
use os_look::Theme;

use super::scroll::ScrollArea;
use super::size::row_height;
use crate::ui::font::text_width;
use crate::ui::rect::{Rect, px};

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

/// Beside the text of a cell, on each side.
pub const CELL_MARGIN: i32 = 8;
/// Between a column and the next one, when there is enough room.
const COLUMN_GAP: i32 = 16;
/// Between the header of a table and the edge of its box, at most.
const BESIDE_HEADER: i32 = 2;

/// Where the rows of a list go: the whole box with its scroll bar, and the space around the rows.
#[derive(Clone, Copy)]
struct Frame {
    field: Rect,
    bar: Rect,
    header_h: i32,
    side: i32,
    above: i32,
    row_h: i32,
}

/// The space between the edge of a list in a box and its rows.
pub fn list_edge(theme: &Theme) -> i32 {
    let line = theme.list.border.0.ceil().max(theme.list.edges.len() as f32);
    let is_round = theme.list.radius[0] > 0.0;
    line as i32 + if is_round { 3 } else { 0 }
}

/// In a box.
pub fn rows_in_box(rect: Rect, node: &UiNode, offset: i32, theme: &Theme) -> RowsPart {
    let edge = list_edge(theme);
    let frame = Frame {
        field: rect,
        bar: ScrollArea::bar_at_edge(rect, edge.min(2), theme),
        header_h: header_height(node, theme),
        side: edge,
        above: edge,
        row_h: row_height(theme),
    };
    rows_in(frame, node, offset, theme)
}

/// Without a box, from edge to edge of a window or of its side.
pub fn rows_on_page(
    rect: Rect,
    node: &UiNode,
    offset: i32,
    at_side: bool,
    theme: &Theme,
) -> RowsPart {
    let room = theme.rows_room(at_side);
    let edge = if theme.is_classic() && !at_side { px(room.above).min(2) } else { 0 };
    let frame = Frame {
        field: rect,
        bar: ScrollArea::bar_at_edge(rect, edge, theme),
        header_h: header_height(node, theme),
        side: px(room.side),
        above: px(room.above),
        row_h: px(room.row_h),
    };
    rows_in(frame, node, offset, theme)
}

/// The height of the rows on a page, with their header and the space around them.
pub fn page_rows_height(node: &UiNode, at_side: bool, theme: &Theme) -> i32 {
    let room = theme.rows_room(at_side);
    all_rows_height(node, px(room.above), px(room.row_h), theme)
}

/// The height at which no row has to scroll.
pub fn all_rows_height(node: &UiNode, above: i32, row_h: i32, theme: &Theme) -> i32 {
    let header_h = header_height(node, theme);
    let above_header = if header_h > 0 { above.min(BESIDE_HEADER) } else { 0 };
    above_header + header_h + count(node) * row_h + above * 2
}

/// 0 for lists, and for tables whose columns have no names.
fn header_height(node: &UiNode, theme: &Theme) -> i32 {
    match node {
        UiNode::Table { headers, .. } if headers.iter().any(|name| !name.is_empty()) => {
            px(theme.head_h())
        }
        _ => 0,
    }
}

fn count(node: &UiNode) -> i32 {
    match node {
        UiNode::Table { rows, .. } => rows.len() as i32,
        UiNode::List { items, .. } => items.len() as i32,
        UiNode::Steps { items, .. } => items.len() as i32,
        _ => 0,
    }
}

/// The rows that fall inside the frame, and a scroll bar when they don't all fit.
fn rows_in(frame: Frame, node: &UiNode, offset: i32, theme: &Theme) -> RowsPart {
    let Frame { field, bar, header_h, side, above, row_h } = frame;
    let row_h = row_h.max(1);
    let has_box = above.min(BESIDE_HEADER);
    let header_y = field.y + if header_h > 0 { has_box } else { 0 };
    let top = header_y + header_h + above;
    let mut view = Rect::new(field.x + side, top, field.w - side * 2, field.bottom() - above - top);
    let count = count(node);
    let fitting = view.h / row_h;
    let mut scroll = None;
    if count > fitting {
        view.w = (bar.x - view.x).max(0);
        // Whole rows only, so that the last one can be scrolled fully into view.
        let visible_h = fitting * row_h;
        let below = Rect::new(bar.x, bar.y + header_h, bar.w, bar.h - header_h);
        scroll = Some(ScrollArea::new(field, below, count * row_h, visible_h, offset, theme));
    }
    let offset = scroll.as_ref().map_or(0, |scroll| scroll.offset);
    let last = (offset + view.h + row_h - 1) / row_h;
    let rows = (offset / row_h..last.min(count)).map(|index| {
        (index as usize, Rect::new(view.x, view.y + index * row_h - offset, view.w, row_h))
    });
    let rows = rows.collect();

    let edge = side.min(has_box);
    let header = Rect::new(field.x + edge, header_y, field.w - edge * 2, header_h);
    let UiNode::Table { headers, rows: cells, icons, tones, tone_column, .. } = node else {
        let has_icons = matches!(node, UiNode::List { icons, .. } if !icons.is_empty());
        let picture_w = if has_icons { picture_width(theme) } else { 0 };
        let notes_w = notes_width(node, theme).min(view.w / 2);
        let mut columns = vec![(view.x + picture_w, view.w - picture_w - notes_w)];
        if notes_w > 0 {
            columns.push((view.right() - notes_w, notes_w));
        }
        return RowsPart { view, header, columns, last_is_right: notes_w > 0, rows, scroll };
    };
    let labels = tone_column.filter(|_| !tones.is_empty());
    let columns = columns(headers, cells, (!icons.is_empty(), labels), view, theme);
    let last_is_right = columns.len() > 1 && has_numbers(cells, columns.len() - 1);
    RowsPart { view, header, columns, last_is_right, rows, scroll }
}

/// The space for the picture of a row.
fn picture_width(theme: &Theme) -> i32 {
    px(theme.small_icon()) + 8
}

/// The width of the notes at the right end of the rows of a list. 0 when there are none.
fn notes_width(node: &UiNode, theme: &Theme) -> i32 {
    let UiNode::List { notes, tones, .. } = node else { return 0 };
    let around = if tones.is_empty() { 0 } else { label_margin(theme) };
    match notes.iter().map(|note| text_width(theme.body, note) + around).max() {
        None | Some(0) => 0,
        Some(widest) => widest + CELL_MARGIN * 2,
    }
}

/// The box of a label around its words.
fn label_margin(theme: &Theme) -> i32 {
    px(theme.label_w(""))
}

/// True when every cell of a column that is not empty is a number, also with its unit: `4 KB`.
fn has_numbers(rows: &[Vec<String>], column: usize) -> bool {
    let mut cells = rows.iter().filter_map(|row| row.get(column)).filter(|cell| !cell.is_empty());
    let is_number = |cell: &String| {
        let number = cell.trim_end_matches('%').split_once(' ').map_or(&**cell, |(it, _)| it);
        number.trim_end_matches('%').parse::<f64>().is_ok()
    };
    cells.clone().next().is_some() && cells.all(is_number)
}

/// Every column is as wide as its longest text. The rest goes to the widest one, or to the names
/// beside the pictures when numbers are at the right. When there is not enough, wide columns are cut to an equal share.
fn columns(
    headers: &[String],
    rows: &[Vec<String>],
    (has_icons, labels): (bool, Option<usize>),
    view: Rect,
    theme: &Theme,
) -> Vec<(i32, i32)> {
    let count = rows.iter().map(Vec::len).max().unwrap_or(0).max(headers.len());
    let mut widths = vec![0; count];
    for row in std::iter::once(headers).chain(rows.iter().map(Vec::as_slice)) {
        for (width, text) in widths.iter_mut().zip(row) {
            *width = (*width).max(text_width(theme.body, text) + CELL_MARGIN * 2);
        }
    }
    if let Some(width) = labels.and_then(|column| widths.get_mut(column)) {
        *width += label_margin(theme);
    }
    let picture_w = if has_icons { picture_width(theme) } else { 0 };
    let room = view.w - picture_w;
    if widths.iter().sum::<i32>() > room {
        let share = room / count as i32;
        let narrow: Vec<_> = widths.iter().copied().filter(|width| *width <= share).collect();
        let others = (count - narrow.len()).max(1) as i32;
        let rest = (room - narrow.iter().sum::<i32>()) / others;
        widths.iter_mut().filter(|width| **width > share).for_each(|width| *width = rest);
    }
    let mut spare = room - widths.iter().sum::<i32>();
    if spare > COLUMN_GAP * count as i32 {
        widths.iter_mut().for_each(|width| *width += COLUMN_GAP);
        spare -= COLUMN_GAP * count as i32;
    }
    let growing = if has_icons && count > 1 && has_numbers(rows, count - 1) {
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

/// From one option to the next.
pub fn radio_pitch(theme: &Theme) -> i32 {
    px(theme.check.max(theme.line_h)) + if theme.is_classic() { 4 } else { 8 }
}

pub fn radio_boxes(rect: Rect, count: usize, theme: &Theme) -> Vec<Rect> {
    let (pitch, h) = (radio_pitch(theme), px(theme.check.max(theme.line_h)));
    (0..count as i32).map(|index| Rect::new(rect.x, rect.y + index * pitch, rect.w, h)).collect()
}

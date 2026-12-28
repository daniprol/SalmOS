//! Words as characters: texts, inputs, terminals and chat logs.

use std::ops::Range;

use os_core::ui::ChatLine;

use super::{Grid, draw_scroll, middle};
use crate::ui::layout::{ChatPart, Fragment, Placed, TerminalPart, TextArea};
use crate::ui::rect::Rect;

/// A text with its lines spread over its box.
pub(super) fn draw_lines(grid: &mut Grid, rect: Rect, content: &str, lines: &[Range<usize>]) {
    let step = rect.h / (lines.len() as i32).max(1);
    for (line, row) in lines.iter().zip(0..) {
        grid.text(rect.x, rect.y + row * step + step / 2, &content[line.clone()]);
    }
}

/// The pieces of a text or a link in a flow, each in its own place.
pub(super) fn draw_fragments(grid: &mut Grid, text: &str, pieces: &[Fragment]) {
    for piece in pieces {
        grid.text(piece.rect.x, middle(piece.rect), &text[piece.range.clone()]);
    }
}

/// `|text____|`, or the placeholder while it is empty.
pub(super) fn draw_one_line(grid: &mut Grid, rect: Rect, placeholder: &str, area: &TextArea) {
    let text = if area.text.is_empty() { placeholder } else { &area.text };
    grid.field(rect, '|', text, '_', '|');
}

/// An input with more lines, between two sides.
pub(super) fn draw_text_area(grid: &mut Grid, placed: &Placed, area: &TextArea) {
    grid.sides(placed.rect);
    grid.clip = area.view.intersect(placed.clip);
    for (line, row) in area.lines.iter().zip(0..) {
        let y = area.y + row * area.line_h + area.line_h / 2;
        grid.text(area.x + 1, y, &area.text[line.clone()]);
    }
    grid.clip = placed.clip;
    draw_scroll(grid, area.scroll.as_ref());
}

pub(super) fn draw_terminal(grid: &mut Grid, part: &TerminalPart) {
    for (row, row_y) in part.shown_rows() {
        grid.text(part.x, row_y + part.line_h / 2, &part.text[row.range.clone()]);
    }
    draw_scroll(grid, part.scroll.as_ref());
}

/// The time and the name are only on the first row of what someone said.
pub(super) fn draw_chat_log(grid: &mut Grid, lines: &[ChatLine], part: &ChatPart) {
    for row in part.shown_rows() {
        let row_y = row.y + part.line_h / 2;
        if let Some(line) = lines.get(row.line).filter(|_| !row.head.is_empty()) {
            grid.text(part.time_x, row_y, &line.time);
            grid.text(part.names_x, row_y, &line.who);
        }
        grid.text(part.words_x, row_y, &part.text[row.words.clone()]);
    }
    draw_scroll(grid, part.scroll.as_ref());
}

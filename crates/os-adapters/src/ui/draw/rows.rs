//! Lists and tables.

use os_core::theme::{Bevel, Color};
use os_core::{IconName, Theme, UiNode};

use super::shapes::{field, field_outline, is_flat, raised, scroll_bar};
use super::smooth::hover_patch;
use super::{is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::font::{LETTER, shorten, text_width};
use crate::ui::icons::TOOL_SIZE;
use crate::ui::layout::{Parts, Placed, RowsPart, Surface};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::ViewState;

pub fn list(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    items: &[String],
    selected: Option<usize>,
) {
    let Parts::Rows(part) = &placed.parts else { return };
    ground(canvas, theme, view, placed);
    rows(canvas, theme, view, placed, part, selected, |index, _| {
        items.get(index).map_or("", String::as_str)
    });
}

/// The box around the rows. On the page of a window there is none.
fn ground(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    if placed.surface == Surface::Page {
        return;
    }
    field(canvas, theme, placed.rect);
    if is_smooth(theme) && is_focused(view, placed) {
        field_outline(canvas, theme, placed.rect, theme.colors.select);
    }
}

pub fn table(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    let (Parts::Rows(part), UiNode::Table { headers, rows: cells, icons, selected_index, .. }) =
        (&placed.parts, &*placed.node)
    else {
        return;
    };
    ground(canvas, theme, view, placed);
    if part.header.h > 0 {
        header(canvas, theme, placed, part, headers);
    }
    rows(canvas, theme, view, placed, part, *selected_index, |row, column| {
        cells.get(row).and_then(|row| row.get(column)).map_or("", String::as_str)
    });
    pictures(canvas, theme, placed, part, icons, *selected_index);
}

fn header(canvas: &mut Canvas, theme: &Theme, placed: &Placed, part: &RowsPart, titles: &[String]) {
    let colors = &theme.colors;
    let smooth = is_smooth(theme);
    let clip = canvas.clip();
    let header = part.header;
    if smooth {
        canvas.rule(Rect::new(header.x, header.bottom() - 1, header.w, 1), colors.frame);
    } else if is_flat(theme) {
        let line = if theme.bevel == Bevel::Drop { colors.button_text } else { colors.frame };
        canvas.rect(header, colors.button);
        canvas.rect(Rect::new(header.x, header.bottom() - 1, header.w, 1), line);
    }
    for (column, (x, w)) in part.columns.iter().enumerate() {
        let mut cell = Rect::new(*x, header.y, *w, header.h);
        if column == 0 {
            // Above the pictures too.
            cell = Rect::new(header.x, cell.y, cell.right() - header.x, cell.h);
        }
        canvas.set_clip(cell.intersect(clip));
        if !smooth && !is_flat(theme) {
            raised(canvas, theme, cell, colors.button, false, 0);
        }
        let title = titles.get(column).map_or("", String::as_str);
        let y = cell.y + centered(cell.h, LETTER);
        let color = if smooth { colors.dim } else { colors.button_text };
        let margin = indent(theme, placed);
        let x = text_x(theme, part, column, cell, title, margin);
        canvas.text(x, y, title, theme.body_font.into(), color);
    }
    canvas.set_clip(clip);
}

/// Between the edge of a cell and its text.
fn indent(theme: &Theme, placed: &Placed) -> i32 {
    match (placed.surface, is_smooth(theme), &*placed.node) {
        (Surface::Page, ..) => 8,
        (_, true, _) => 6,
        (_, false, UiNode::Table { .. }) => 5,
        (_, false, _) => 4,
    }
}

/// Where the text of a cell starts. Numbers in the last column end at the same place.
fn text_x(
    theme: &Theme,
    part: &RowsPart,
    column: usize,
    cell: Rect,
    text: &str,
    margin: i32,
) -> i32 {
    if part.last_is_right && column + 1 == part.columns.len() {
        cell.right() - margin - text_width(theme.body_font.into(), text)
    } else {
        cell.x + margin
    }
}

/// The part of a row that is highlighted. On the page of a window it does not touch the edges.
fn patch_of(row: Rect, theme: &Theme, placed: &Placed) -> (Rect, i32) {
    match (placed.surface == Surface::Page, is_smooth(theme)) {
        (true, true) => {
            (Rect::new(row.x + 3, row.y, row.w - 6, row.h), i32::from(theme.radius.min(6)))
        }
        (true, false) => (Rect::new(row.x + 1, row.y, row.w - 2, row.h), 0),
        (false, true) => {
            (Rect::new(row.x + 1, row.y, row.w - 2, row.h), i32::from(theme.radius.min(5)))
        }
        (false, false) => (row, 0),
    }
}

/// The color of text in a row that is not selected.
fn row_ink(theme: &Theme, placed: &Placed) -> Color {
    if placed.surface == Surface::Page { theme.colors.text } else { theme.colors.field_text }
}

/// The rows of a list or table. `text_of` gives the text by row and column.
fn rows<'t>(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    part: &RowsPart,
    selected: Option<usize>,
    text_of: impl Fn(usize, usize) -> &'t str,
) {
    let colors = &theme.colors;
    let clip = canvas.clip();
    let smooth = is_smooth(theme);
    let margin = indent(theme, placed);
    let face = theme.body_font.into();
    let shown = part.view.intersect(clip);
    for (index, row) in &part.rows {
        canvas.set_clip(shown);
        let (patch, radius) = patch_of(*row, theme, placed);
        let is_selected = selected == Some(*index);
        let ink = if is_selected { colors.select_text } else { row_ink(theme, placed) };
        if is_selected {
            canvas.round(patch, radius, colors.select);
            if !smooth && is_focused(view, placed) {
                canvas.dotted(patch, ink);
            }
        } else if smooth && is_hovered(view, placed) && view.hovered_item == Some(*index) {
            hover_patch(canvas, patch, radius as f32, colors.select);
        }
        for (column, (x, w)) in part.columns.iter().enumerate() {
            let cell = Rect::new(*x, row.y, *w, row.h);
            canvas.set_clip(cell.intersect(shown));
            let text = shorten(face, text_of(*index, column), w - margin - 1);
            let is_detail = placed.surface == Surface::Page && part.last_is_right && column > 0;
            let color = if is_detail && !is_selected { colors.dim } else { ink };
            let x = text_x(theme, part, column, cell, &text, margin);
            canvas.text(x, row.y + centered(row.h, LETTER), &text, face, color);
        }
    }
    canvas.set_clip(clip);
    if let Some(scroll) = &part.scroll {
        scroll_bar(canvas, theme, scroll);
    }
}

/// The picture before the name in every row.
fn pictures(
    canvas: &mut Canvas,
    theme: &Theme,
    placed: &Placed,
    part: &RowsPart,
    icons: &[IconName],
    selected: Option<usize>,
) {
    let clip = canvas.clip();
    canvas.set_clip(part.view.intersect(clip));
    for (index, row) in &part.rows {
        let Some(icon) = icons.get(*index) else { continue };
        let color = match selected == Some(*index) {
            true => theme.colors.select_text,
            false => row_ink(theme, placed),
        };
        let (x, y) = (row.x + indent(theme, placed), row.y + centered(row.h, TOOL_SIZE));
        canvas.tool(x as f32, y as f32, *icon, color);
    }
    canvas.set_clip(clip);
}

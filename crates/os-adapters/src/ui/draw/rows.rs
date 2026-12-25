//! Lists and tables.

use os_core::Theme;
use os_core::theme::Bevel;

use super::shapes::{field, field_outline, is_flat, raised, scroll_bar};
use super::smooth::hover_patch;
use super::{is_focused, is_hovered};
use crate::ui::canvas::Canvas;
use crate::ui::font::{LETTER, shorten};
use crate::ui::layout::{Parts, Placed, RowsPart};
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

fn ground(canvas: &mut Canvas, theme: &Theme, view: &ViewState, placed: &Placed) {
    field(canvas, theme, placed.rect);
    if is_smooth(theme) && is_focused(view, placed) {
        field_outline(canvas, theme, placed.rect, theme.colors.select);
    }
}

pub fn table(
    canvas: &mut Canvas,
    theme: &Theme,
    view: &ViewState,
    placed: &Placed,
    headers: &[String],
    cells: &[Vec<String>],
    selected: Option<usize>,
) {
    let Parts::Rows(part) = &placed.parts else { return };
    let colors = &theme.colors;
    ground(canvas, theme, view, placed);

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
        let cell = Rect::new(*x, header.y, *w, header.h);
        canvas.set_clip(cell.intersect(clip));
        if !smooth && !is_flat(theme) {
            raised(canvas, theme, cell, colors.button, false, 0);
        }
        let title = headers.get(column).map_or("", String::as_str);
        let y = cell.y + centered(cell.h, LETTER);
        let (indent, color) = if smooth { (6, colors.dim) } else { (5, colors.button_text) };
        canvas.text(x + indent, y, title, theme.body_font.into(), color);
    }
    canvas.set_clip(clip);
    rows(canvas, theme, view, placed, part, selected, |row, column| {
        cells.get(row).and_then(|row| row.get(column)).map_or("", String::as_str)
    });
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
    let is_table = part.header.h > 0;
    let smooth = is_smooth(theme);
    let indent = match (is_table, smooth) {
        (true, false) => 5,
        (false, false) => 4,
        (_, true) => 6,
    };
    let radius = i32::from(theme.radius.min(5));
    let shown = part.view.intersect(clip);
    for (index, row) in &part.rows {
        canvas.set_clip(shown);
        let mut color = colors.field_text;
        let patch = Rect::new(row.x + 1, row.y, row.w - 2, row.h);
        if selected == Some(*index) {
            color = colors.select_text;
            if smooth {
                canvas.round(patch, radius, colors.select);
            } else {
                canvas.rect(*row, colors.select);
                if is_focused(view, placed) {
                    canvas.dotted(*row, color);
                }
            }
        } else if smooth && is_hovered(view, placed) && view.hovered_item == Some(*index) {
            hover_patch(canvas, patch, radius as f32, colors.select);
        }
        for (column, (x, w)) in part.columns.iter().enumerate() {
            canvas.set_clip(Rect::new(*x, row.y, *w, row.h).intersect(shown));
            let y = row.y + centered(row.h, LETTER);
            let face = theme.body_font.into();
            let text = shorten(face, text_of(*index, column), w - indent - 1);
            canvas.text(x + indent, y, &text, face, color);
        }
    }
    canvas.set_clip(clip);
    if let Some(scroll) = &part.scroll {
        scroll_bar(canvas, theme, scroll);
    }
}

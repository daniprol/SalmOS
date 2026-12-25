//! Lists and tables.

use os_core::Theme;
use os_core::theme::Bevel;

use super::controls::is_focused;
use super::shapes::{field, is_flat, raised, scroll_bar};
use crate::ui::canvas::Canvas;
use crate::ui::font::LETTER;
use crate::ui::layout::{Parts, Placed, RowsPart};
use crate::ui::rect::{Rect, centered};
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
    field(canvas, theme, placed.rect);
    rows(canvas, theme, part, selected, is_focused(view, placed), |index, _| {
        items.get(index).map_or("", String::as_str)
    });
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
    field(canvas, theme, placed.rect);

    let clip = canvas.clip();
    let header = part.header;
    if is_flat(theme) {
        let line = if theme.bevel == Bevel::Drop { colors.button_text } else { colors.frame };
        canvas.rect(header, colors.button);
        canvas.rect(Rect::new(header.x, header.bottom() - 1, header.w, 1), line);
    }
    for (column, (x, w)) in part.columns.iter().enumerate() {
        let cell = Rect::new(*x, header.y, *w, header.h);
        canvas.set_clip(cell.intersect(clip));
        if !is_flat(theme) {
            raised(canvas, theme, cell, colors.button, false, 0);
        }
        let title = headers.get(column).map_or("", String::as_str);
        let y = cell.y + centered(cell.h, LETTER);
        canvas.text(x + 5, y, title, theme.body_font.into(), colors.button_text);
    }
    canvas.set_clip(clip);
    rows(canvas, theme, part, selected, is_focused(view, placed), |row, column| {
        cells.get(row).and_then(|row| row.get(column)).map_or("", String::as_str)
    });
}

/// The rows of a list or table. `text_of` gives the text by row and column.
fn rows<'t>(
    canvas: &mut Canvas,
    theme: &Theme,
    part: &RowsPart,
    selected: Option<usize>,
    focused: bool,
    text_of: impl Fn(usize, usize) -> &'t str,
) {
    let colors = &theme.colors;
    let clip = canvas.clip();
    let is_table = part.header.h > 0;
    let indent = if is_table { 5 } else { 4 };
    let view = part.view.intersect(clip);
    for (index, row) in &part.rows {
        canvas.set_clip(view);
        let mut color = colors.field_text;
        if selected == Some(*index) {
            canvas.rect(*row, colors.select);
            color = colors.select_text;
            if focused {
                canvas.dotted(*row, color);
            }
        }
        for (column, (x, w)) in part.columns.iter().enumerate() {
            canvas.set_clip(Rect::new(*x, row.y, *w, row.h).intersect(view));
            let y = row.y + centered(row.h, LETTER);
            canvas.text(x + indent, y, text_of(*index, column), theme.body_font.into(), color);
        }
    }
    canvas.set_clip(clip);
    if let Some(scroll) = &part.scroll {
        scroll_bar(canvas, theme, scroll);
    }
}

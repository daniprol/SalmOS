//! The lines of a document as characters, with their numbers.

use super::{CELL_W, Grid, draw_scroll};
use crate::ui::layout::{DocumentPart, Placed};

pub(super) fn draw_document(grid: &mut Grid, placed: &Placed, part: &DocumentPart) {
    grid.sides(placed.rect);
    grid.clip = part.numbers.union(part.view).intersect(placed.clip);
    for row in &part.rows {
        let y = row.rect.y + row.rect.h / 2;
        if row.range.start == 0 && part.numbers.w > 0 {
            let number = (row.line + 1).to_string();
            grid.text(part.numbers.x + CELL_W, y, &number);
        }
        match &row.letters {
            Some(letters) => grid.text(row.rect.x, y, &letters.text[row.range.clone()]),
            None => grid.text(row.rect.x, y, "..."),
        }
    }
    grid.clip = placed.clip;
    draw_scroll(grid, part.scroll.as_ref());
}

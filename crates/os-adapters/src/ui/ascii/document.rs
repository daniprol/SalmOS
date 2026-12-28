//! The lines of a document as characters, with their numbers.

use os_core::UiNode;
use os_core::document::column_name;

use super::{CELL_W, Grid, draw_scroll};
use crate::ui::layout::document::PICTURE;
use crate::ui::layout::{DocumentPart, Placed, Sheet};

pub(super) fn draw_document(grid: &mut Grid, placed: &Placed, part: &DocumentPart) {
    let UiNode::Document { seen: Some(seen), .. } = &*placed.node else { return };
    grid.sides(placed.rect);
    grid.clip = part.numbers.union(part.view).intersect(placed.clip);
    if let Some(sheet) = &part.sheet {
        draw_cells(grid, part, sheet);
        grid.clip = placed.clip;
        draw_scroll(grid, part.scroll.as_ref());
        return;
    }
    for row in &part.gone {
        let y = row.rect.y + row.rect.h / 2;
        grid.text(part.numbers.x + CELL_W, y, "-");
        grid.text(row.rect.x, y, row.letters.as_ref().map_or("", |letters| &letters.text));
    }
    for row in &part.rows {
        let y = row.rect.y + row.rect.h / 2;
        if row.range.start == 0 && part.numbers.w > 0 {
            let number = (row.line + 1).to_string();
            grid.text(part.numbers.x + CELL_W, y, &number);
        }
        let number = if row.range.start == 0 { seen.number(row.line) } else { "" };
        grid.text(row.rect.x - number.len() as i32 * CELL_W, y, number);
        match &row.letters {
            Some(letters) => {
                let words = letters.text[row.range.clone()].replace(PICTURE, "[=]");
                grid.text(row.rect.x, y, &words);
            }
            None => grid.text(row.rect.x, y, "..."),
        }
    }
    grid.clip = placed.clip;
    draw_scroll(grid, part.scroll.as_ref());
}

fn draw_cells(grid: &mut Grid, part: &DocumentPart, sheet: &Sheet) {
    let clip = grid.clip;
    grid.clip = clip.union(sheet.heads);
    for (column, (x, w)) in sheet.columns.iter().enumerate() {
        if x + w > part.view.x && *x < part.view.right() {
            grid.text(*x + CELL_W, sheet.heads.y + sheet.heads.h / 2, &column_name(column));
        }
    }
    grid.clip = clip;
    for ((row, cells), number) in part.rows.iter().zip(&sheet.cells).zip(&sheet.numbers) {
        let y = row.rect.y + part.row_h / 2;
        grid.text(part.numbers.x, y, &number.to_string());
        for (column, cell) in cells.iter().flatten().enumerate() {
            let Some(place) = sheet.cell(row, column) else { break };
            grid.clip = clip.intersect(place).intersect(part.view);
            grid.text(place.x + CELL_W, y, &cell.text.replace('\n', " "));
        }
        grid.clip = clip;
    }
}

//! A document as a table: the names of the columns, the numbers of the rows, and the cells between them.

use os_core::document::column_name;
use os_look::canvas::rect;

use super::Painter;
use crate::ui::layout::document::CELL_MARGIN;
use crate::ui::layout::{DocumentPart, DocumentRow, Sheet};
use crate::ui::rect::Rect;

/// Around the selected cells.
const FRAME: f32 = 2.0;

impl Painter<'_> {
    pub(super) fn sheet(&mut self, part: &DocumentPart, sheet: &Sheet) {
        let theme = self.ui.t;
        let line_w = self.ui.c.hair(theme.line_w());
        let view = part.view;
        let shown: Vec<usize> = (0..sheet.columns.len())
            .filter(|column| {
                let (x, w) = sheet.columns[*column];
                x < view.right() && x + w > view.x
            })
            .collect();
        self.sheet_names(part, sheet, &shown);
        self.ui.c.clip(view.into(), [0.0; 4]);
        let chosen = self.chosen_cells(part, sheet);
        if let Some(chosen) = chosen {
            self.ui.c.rect(chosen.into(), theme.accent.a(22));
        }
        for (row, cells) in part.rows.iter().zip(&sheet.cells) {
            let Some(cells) = cells else {
                self.missing_line(row);
                continue;
            };
            for column in &shown {
                if let (Some(text), Some(place)) = (cells.get(*column), sheet.cell(row, *column)) {
                    self.cell(text, place, part.row_h);
                }
            }
        }
        let last = part.rows.last().map_or(view.y, |row| row.rect.bottom()).min(view.bottom());
        for row in &part.rows {
            let y = row.rect.bottom() as f32 - line_w;
            self.ui.c.rect(rect(view.x as f32, y, view.w as f32, line_w), theme.line);
        }
        for column in &shown {
            let (x, w) = sheet.columns[*column];
            let h = (last - view.y) as f32;
            self.ui.c.rect(rect((x + w) as f32 - line_w, view.y as f32, line_w, h), theme.line);
        }
        if let Some(chosen) = chosen {
            let color = if part.caret.is_some() { theme.accent } else { theme.dim };
            // On the lines between the cells, not inside of them.
            let place = rect(
                chosen.x as f32 - line_w,
                chosen.y as f32 - line_w,
                chosen.w as f32 + line_w,
                chosen.h as f32 + line_w,
            );
            self.ui.c.ring(place, [0.0; 4], FRAME, &os_look::skin::Fill::Solid(color));
        }
        if let Some(area) = &sheet.typed {
            let place = Rect { x: area.view.x - 2, w: area.view.w + 4, ..area.view };
            self.ui.c.rect(place.into(), theme.paper());
            let ring = os_look::skin::Fill::Solid(theme.accent);
            self.ui.c.ring(place.into(), [0.0; 4], FRAME, &ring);
            self.ui.c.clip(area.view.into(), [0.0; 4]);
            self.text_area(area, "", theme.text);
            self.ui.c.unclip();
        }
        self.ui.c.unclip();
    }

    /// The names above and the numbers beside the cells.
    fn sheet_names(&mut self, part: &DocumentPart, sheet: &Sheet, shown: &[usize]) {
        let theme = self.ui.t;
        let line_w = self.ui.c.hair(theme.line_w());
        let (heads, numbers) = (sheet.heads, part.numbers);
        let top = Rect { x: numbers.x, w: heads.right() - numbers.x, ..heads };
        self.ui.c.rect(top.into(), theme.quiet_ground());
        self.ui.c.rect(numbers.into(), theme.quiet_ground());
        self.ui.c.clip(heads.into(), [0.0; 4]);
        for column in shown {
            let (x, w) = sheet.columns[*column];
            let place = Rect { x, w, ..heads };
            let is_chosen = (sheet.block.left..=sheet.block.right).contains(column);
            self.name_of(place, &column_name(*column), 0.5, is_chosen);
            let edge = rect((x + w) as f32 - line_w, place.y as f32, line_w, place.h as f32);
            self.ui.c.rect(edge, theme.line);
        }
        self.ui.c.unclip();
        self.ui.c.clip(numbers.into(), [0.0; 4]);
        for row in &part.rows {
            let place = Rect { x: numbers.x, w: numbers.w, h: part.row_h, y: row.rect.y };
            let is_chosen = sheet.has_row(row, part.row_h);
            self.name_of(place, &(row.line + 1).to_string(), 0.5, is_chosen);
        }
        self.ui.c.unclip();
        let below = rect(top.x as f32, top.bottom() as f32 - line_w, top.w as f32, line_w);
        self.ui.c.rect(below, theme.line);
        let h = (numbers.bottom() - top.y) as f32;
        let beside = rect(numbers.right() as f32 - line_w, top.y as f32, line_w, h);
        self.ui.c.rect(beside, theme.line);
    }

    fn name_of(&mut self, place: Rect, name: &str, align: f32, is_chosen: bool) {
        let theme = self.ui.t;
        if is_chosen {
            self.ui.c.rect(place.into(), theme.accent.a(22));
        }
        let ink = if is_chosen { theme.text } else { theme.dim };
        self.ui.c.label(place.into(), name, theme.small, ink, align);
    }

    /// Several lines are below each other. Numbers end at the right edge, so that they can be compared.
    fn cell(&mut self, text: &str, place: Rect, row_h: i32) {
        let theme = self.ui.t;
        let room = Rect { x: place.x + CELL_MARGIN, w: place.w - CELL_MARGIN * 2, ..place };
        let align = if is_number(text) { 1.0 } else { 0.0 };
        for (line, text) in (0..).zip(text.lines()) {
            let line = Rect { y: place.y + line * row_h, h: row_h, ..room };
            self.ui.c.label_cut(line.into(), text, theme.body, theme.text, align);
        }
    }

    /// The box around the selected cells, as far as their rows are on the screen.
    fn chosen_cells(&self, part: &DocumentPart, sheet: &Sheet) -> Option<Rect> {
        let is_chosen = |row: &&DocumentRow| sheet.has_row(row, part.row_h);
        let mut rows = part.rows.iter().filter(is_chosen);
        let first = rows.next()?;
        let last = rows.next_back().unwrap_or(first);
        let right = sheet.block.right.min(sheet.columns.len().checked_sub(1)?);
        Some(sheet.cell(first, sheet.block.left)?.union(sheet.cell(last, right)?))
    }
}

/// Such as `-1,250.50`, `3 %` and `12 €`, but no dates and no names with a number.
fn is_number(text: &str) -> bool {
    let text = text.trim().trim_start_matches(['-', '+']);
    let text = text.trim_matches(|sign| "$€£% ".contains(sign));
    let is_part = |sign: char| sign.is_ascii_digit() || matches!(sign, '.' | ',' | ' ');
    text.starts_with(|sign: char| sign.is_ascii_digit()) && text.chars().all(is_part)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_told_from_dates_and_names() {
        assert!(["5", "-1,250.50", "3 %", "$12", "12 €"].into_iter().all(is_number));
        assert!(!["", "-", "2024-01-02", "A5", "5th", "1.2.x"].into_iter().any(is_number));
    }
}

//! A document as a table: the names of the columns, the numbers of the rows, and the cells between them.

use os_core::document::column_name;
use os_core::document::looks::{CellStyle, Side};
use os_core::document::results::ShownKind;
use os_look::canvas::rect;
use os_look::skin::{Rgba, hex};
use os_look::theme::{Theme, contrast};

use super::Painter;
use crate::ui::font::text_width;
use crate::ui::layout::document::{CELL_MARGIN, CellText};
use crate::ui::layout::{DocumentPart, Sheet};
use crate::ui::rect::Rect;

/// Around the selected cells.
const FRAME: f32 = 2.0;
/// The sign for a comment.
const COMMENT_CORNER: f32 = 7.0;
/// A long text goes on over so many empty cells.
const COLUMNS_TO_COVER: usize = 12;
/// Between the letters of a cell and its ground. People choose faint colors on purpose too.
const LEAST_CONTRAST: f32 = 2.0;

impl Painter<'_> {
    pub(super) fn sheet(&mut self, part: &DocumentPart, sheet: &Sheet) {
        let theme = self.ui.theme;
        let line_w = self.ui.canvas.hair(theme.line_w());
        let view = part.view;
        let shown: Vec<usize> = (0..sheet.columns.len())
            .filter(|column| {
                let (x, w) = sheet.columns[*column];
                w > 0 && x < view.right() && x + w > view.x
            })
            .collect();
        self.sheet_names(part, sheet, &shown);
        self.ui.canvas.clip(view.into(), [0.0; 4]);
        self.grounds(part, sheet, &shown);
        let chosen = part.chosen_cells();
        if let Some(chosen) = chosen {
            self.ui.canvas.rect(chosen.into(), theme.accent.alpha(22));
        }
        for (row, cells) in part.rows.iter().zip(&sheet.cells) {
            let Some(cells) = cells else {
                self.missing_line(row);
                continue;
            };
            // A long text can begin on the left of the view.
            let first = shown.first().map_or(0, |first| first.saturating_sub(COLUMNS_TO_COVER));
            for column in first..shown.last().map_or(0, |last| last + 1) {
                if let (Some(cell), Some(place)) = (cells.get(column), sheet.cell(row, column)) {
                    self.comment_sign(cell, place, line_w);
                    self.cell(cell, place, free_beside(sheet, cells, column), part.row_h);
                }
            }
        }
        let last = part.rows.last().map_or(view.y, |row| row.rect.bottom()).min(view.bottom());
        for row in &part.rows {
            let y = row.rect.bottom() as f32 - line_w;
            self.ui.canvas.rect(rect(view.x as f32, y, view.w as f32, line_w), theme.line);
        }
        for column in &shown {
            let (x, w) = sheet.columns[*column];
            let h = (last - view.y) as f32;
            self.ui
                .canvas
                .rect(rect((x + w) as f32 - line_w, view.y as f32, line_w, h), theme.line);
        }
        self.large_cells(part, sheet, line_w);
        if let Some(chosen) = chosen {
            let color = if part.caret.is_some() { theme.accent } else { theme.dim };
            // On the lines between the cells, not inside of them.
            let place = rect(
                chosen.x as f32 - line_w,
                chosen.y as f32 - line_w,
                chosen.w as f32 + line_w,
                chosen.h as f32 + line_w,
            );
            self.ui.canvas.ring(place, [0.0; 4], FRAME, &os_look::skin::Fill::Solid(color));
            if part.caret.is_some() {
                self.caret = Some(chosen);
            }
            if let Some(handle) = part.handle() {
                self.ui.canvas.rect(handle.inset(-1).into(), theme.paper());
                self.ui.canvas.rect(handle.into(), theme.accent);
            }
        }
        if let Some(area) = &sheet.typed {
            let place = Rect { x: area.view.x - 2, w: area.view.w + 4, ..area.view };
            self.ui.canvas.rect(place.into(), theme.paper());
            let ring = os_look::skin::Fill::Solid(theme.accent);
            self.ui.canvas.ring(place.into(), [0.0; 4], FRAME, &ring);
            self.ui.canvas.clip(area.view.into(), [0.0; 4]);
            self.text_area(area, "", theme.text);
            self.ui.canvas.unclip();
        }
        self.ui.canvas.unclip();
    }

    /// The colors of the cells, below what is selected.
    fn grounds(&mut self, part: &DocumentPart, sheet: &Sheet, shown: &[usize]) {
        for (row, cells) in part.rows.iter().zip(&sheet.cells) {
            let Some(cells) = cells else { continue };
            for column in shown {
                let ground = cells.get(*column).and_then(|cell| self.ground_of(cell));
                if let (Some(ground), Some(place)) = (ground, sheet.cell(row, *column)) {
                    self.ui.canvas.rect(place.into(), ground);
                }
            }
        }
    }

    fn ground_of(&self, cell: &CellText) -> Option<Rgba> {
        let found = cell.is_found.then(|| self.ui.theme.found_ground());
        found.or_else(|| cell.style.ground.map(hex))
    }

    /// Those that are several in one lie over the lines between their cells.
    fn large_cells(&mut self, part: &DocumentPart, sheet: &Sheet, line_w: f32) {
        let theme = self.ui.theme;
        for (block, place, cell) in &sheet.large {
            let ground = self.ground_of(cell).unwrap_or(theme.paper());
            let inside = rect(
                place.x as f32,
                place.y as f32,
                place.w as f32 - line_w,
                place.h as f32 - line_w,
            );
            self.ui.canvas.rect(inside, ground);
            if part.chosen_cells().is_some() && block.touches(&sheet.block) {
                self.ui.canvas.rect(inside, theme.accent.alpha(22));
            }
            // In the middle, like in Excel with several rows.
            let lines = cell.text.lines().count().max(1) as i32;
            let y = place.y + ((place.h - lines * part.row_h) / 2).max(0);
            self.comment_sign(cell, *place, line_w);
            self.cell(cell, Rect { y, ..*place }, 0, part.row_h);
        }
    }

    /// The small corner that says that there is a comment.
    fn comment_sign(&mut self, cell: &CellText, place: Rect, line_w: f32) {
        if !cell.has_comment {
            return;
        }
        let (right, top) = (place.right() as f32 - line_w, place.y as f32);
        let corner = self.ui.theme.space(COMMENT_CORNER);
        self.ui
            .folded_corner(rect(right - corner, top, corner, corner), self.ui.theme.warning_ink());
    }

    /// The names above and the numbers beside the cells.
    fn sheet_names(&mut self, part: &DocumentPart, sheet: &Sheet, shown: &[usize]) {
        let theme = self.ui.theme;
        let line_w = self.ui.canvas.hair(theme.line_w());
        let (heads, numbers) = (sheet.heads, part.numbers);
        let top = Rect { x: numbers.x, w: heads.right() - numbers.x, ..heads };
        self.ui.canvas.rect(top.into(), theme.quiet_ground());
        self.ui.canvas.rect(numbers.into(), theme.quiet_ground());
        self.ui.canvas.clip(heads.into(), [0.0; 4]);
        for column in shown {
            let (x, w) = sheet.columns[*column];
            let place = Rect { x, w, ..heads };
            let is_chosen = (sheet.block.left..=sheet.block.right).contains(column);
            self.name_of(place, &column_name(*column), 0.5, is_chosen);
            let edge = rect((x + w) as f32 - line_w, place.y as f32, line_w, place.h as f32);
            self.ui.canvas.rect(edge, theme.line);
        }
        self.ui.canvas.unclip();
        self.ui.canvas.clip(numbers.into(), [0.0; 4]);
        for (row, number) in part.rows.iter().zip(&sheet.numbers) {
            let place = Rect { x: numbers.x, w: numbers.w, h: part.row_h, y: row.rect.y };
            let is_chosen = sheet.has_row(row, part.row_h);
            self.name_of(place, &number.to_string(), 0.5, is_chosen);
        }
        self.ui.canvas.unclip();
        let below = rect(top.x as f32, top.bottom() as f32 - line_w, top.w as f32, line_w);
        self.ui.canvas.rect(below, theme.line);
        let h = (numbers.bottom() - top.y) as f32;
        let beside = rect(numbers.right() as f32 - line_w, top.y as f32, line_w, h);
        self.ui.canvas.rect(beside, theme.line);
    }

    fn name_of(&mut self, place: Rect, name: &str, align: f32, is_chosen: bool) {
        let theme = self.ui.theme;
        if is_chosen {
            self.ui.canvas.rect(place.into(), theme.accent.alpha(22));
        }
        let ink = if is_chosen { theme.text } else { theme.dim };
        self.ui.canvas.label(place.into(), name, theme.small, ink, align);
    }

    /// Several lines are below each other. Numbers end at the right edge, so that they can be compared. A text
    /// that is too long goes on over the empty cells beside it, which are `free` pixels wide.
    fn cell(&mut self, cell: &CellText, place: Rect, free: i32, row_h: i32) {
        let theme = self.ui.theme;
        let align = match cell.kind {
            Some(ShownKind::Number) => 1.0,
            Some(ShownKind::Error) => 0.5,
            Some(ShownKind::Words) => 0.0,
            None if is_number(&cell.text) => 1.0,
            None => 0.0,
        };
        let style = &cell.style;
        let align = match style.side {
            Some(Side::Left) => 0.0,
            Some(Side::Center) => 0.5,
            Some(Side::Right) => 1.0,
            None => align,
        };
        let ink = match cell.kind {
            Some(ShownKind::Error) => theme.warning_ink(),
            _ => ink_of(style, theme),
        };
        let font = if style.bold { theme.strong } else { theme.body };
        let font = if style.italic { font.leaning() } else { font };
        let more = if align == 0.0 { free } else { 0 };
        let room = Rect { x: place.x + CELL_MARGIN, w: place.w + more - CELL_MARGIN * 2, ..place };
        for (line, text) in (0..).zip(cell.text.lines()) {
            let line = Rect { y: place.y + line * row_h, h: row_h, ..room };
            self.ui.canvas.label_cut(line.into(), text, font, ink, align);
            if !style.underlined && !style.struck {
                continue;
            }
            let w = text_width(font, text).min(line.w);
            let x = line.x + ((line.w - w) as f32 * align) as i32;
            let letters = Rect { x, w, ..line };
            if style.underlined {
                self.ui.under_letters(letters.into(), ink);
            }
            if style.struck {
                self.ui.through_letters(letters.into(), ink);
            }
        }
    }
}

/// The color of the letters. Most files expect white paper, but the theme can be dark, so a color that nobody
/// could read there gives way.
fn ink_of(style: &CellStyle, theme: &Theme) -> Rgba {
    let ground = style.ground.map_or(theme.paper(), hex);
    let can_read = |ink: &Rgba| contrast(*ink, ground) >= LEAST_CONTRAST;
    let wanted = style.ink.map(hex).filter(can_read);
    let usual = || Some(theme.text).filter(can_read);
    wanted.or_else(usual).unwrap_or_else(|| {
        let (black, white) = (hex(0), hex(0xff_ff_ff));
        if contrast(black, ground) > contrast(white, ground) { black } else { white }
    })
}

/// How many pixels are empty on the right of a cell.
fn free_beside(sheet: &Sheet, cells: &[CellText], column: usize) -> i32 {
    let is_free = |column: &usize| cells.get(*column).is_none_or(|cell| cell.text.is_empty());
    let columns = (column + 1..sheet.columns.len()).take(COLUMNS_TO_COVER);
    columns.take_while(is_free).map(|column| sheet.columns[column].1).sum()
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

//! A comparison: what was, and what is new.

use os_core::DiffKind;
use os_look::canvas::rect;
use os_look::widgets::Change;

use super::Painter;
use crate::ui::layout::Placed;
use crate::ui::layout::diff::{DiffCell, DiffPart, RowContent};
use crate::ui::rect::Rect;

impl Painter<'_> {
    pub(super) fn diff(&mut self, placed: &Placed, part: &DiffPart) {
        let theme = self.ui.theme;
        let Rect { x, y, w, .. } = placed.rect;
        // A comparison can be much longer than what is shown of it.
        let seen = placed.clip.y - y..placed.clip.bottom() - y;
        let shown = part.rows.iter().filter(|row| row.y < seen.end && row.y + row.h > seen.start);
        for row in shown {
            let ground = Rect::new(x, y + row.y, w, row.h);
            match &row.content {
                RowContent::File(path) => self.ui.diff_file(ground.into(), path),
                RowContent::Skipped(text) => {
                    self.ui.canvas.rect(ground.into(), theme.quiet_ground());
                    let line = Rect::new(x + part.text_x, ground.y, w - part.text_x, row.h);
                    self.ui.canvas.label_cut(line.into(), text, theme.small, theme.dim, 0.0);
                }
                RowContent::Lines([left, right]) => {
                    let [left_w, right_w] = part.columns;
                    let left_side = Rect { w: left_w, ..ground };
                    self.diff_cell(left_side, 0, left.as_ref(), part);
                    if right_w > 0 {
                        let right_side = Rect::new(x + left_w, ground.y, right_w, row.h);
                        self.diff_cell(right_side, 1, right.as_ref(), part);
                        let line = os_look::Rect::from(right_side);
                        self.ui.stand(line.x, line.y, line.h);
                    }
                }
            }
        }
    }

    fn diff_cell(&mut self, ground: Rect, column: usize, cell: Option<&DiffCell>, part: &DiffPart) {
        let theme = self.ui.theme;
        let (change, sign) = match cell.map(|cell| cell.kind) {
            Some(DiffKind::Added) => (Some(Change::Added), "+"),
            Some(DiffKind::Removed) => (Some(Change::Removed), "−"),
            Some(_) => (None, ""),
            None => (Some(Change::Nothing), ""),
        };
        let colors = change.map(|change| theme.change_colors(change));
        if let Some((color, _)) = colors {
            self.ui.canvas.rect(ground.into(), color);
        }
        let Some(cell) = cell else { return };
        let line_h = part.line_h as f32;
        let (x, y) = (ground.x as f32, ground.y as f32);
        let text_x = x + part.text_x as f32;
        if let Some(number) = cell.number {
            let place = rect(x, y, part.number_w as f32 - 8.0, line_h);
            self.ui.canvas.label(place, &number.to_string(), part.font, theme.dim, 1.0);
        }
        let place = rect(x + part.number_w as f32, y, part.letter_w, line_h);
        self.ui.canvas.label(place, sign, part.font, theme.text, 0.0);
        let per_piece = part.letters_per_piece(column);
        for (index, piece) in cell.pieces.iter().enumerate() {
            let line_y = y + index as f32 * line_h;
            let before = index * per_piece;
            let from = cell.changed.start.saturating_sub(before).min(per_piece);
            let to = cell.changed.end.saturating_sub(before).min(per_piece);
            if let Some((_, strong)) = colors.filter(|_| from < to) {
                let left = text_x + from as f32 * part.letter_w;
                let mark = rect(left, line_y, (to - from) as f32 * part.letter_w, line_h);
                self.ui.canvas.rect(mark, strong);
            }
            let place = rect(text_x, line_y, 0.0, line_h);
            self.ui.canvas.label(place, piece, part.font, theme.text, 0.0);
        }
    }
}

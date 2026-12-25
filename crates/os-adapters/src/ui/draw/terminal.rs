//! A terminal: light letters on a dark ground, with a block as the caret.

use os_core::ui::LineStyle;
use os_look::canvas::rect;
use os_look::skin::Rgba;

use super::Painter;
use crate::ui::layout::{Placed, TerminalPart, TerminalRow};

impl Painter<'_> {
    pub(super) fn terminal(&mut self, placed: &Placed, part: &TerminalPart) {
        let theme = self.ui.t;
        let colors = theme.term;
        if part.fills_window {
            self.ui.c.rect(placed.rect.into(), colors.back);
        } else {
            self.ui.c.skin(placed.rect.into(), &theme.list.clone().fill(colors.back));
        }
        for (row, y) in part.shown_rows() {
            let ink = match row.style {
                LineStyle::Output | LineStyle::Command => colors.text,
                LineStyle::Error => colors.error,
                LineStyle::Dim => colors.dim,
            };
            let prompt_end = row.prompt_end.clamp(row.range.start, row.range.end);
            self.letters(part, y, row.range.start..prompt_end, row, colors.prompt);
            self.letters(part, y, prompt_end..row.range.end, row, ink);
            let start = part.selection.start.max(row.range.start);
            let end = part.selection.end.min(row.range.end);
            if start < end {
                let (left, right) = (part.x_of(row, start).floor(), part.x_of(row, end).ceil());
                let ground = rect(left, y as f32, right - left, part.line_h as f32);
                self.ui.c.rect(ground, colors.text);
                self.letters(part, y, start..end, row, colors.back);
            }
        }
        if let Some(caret) = part.caret {
            self.block_caret(placed, part, caret);
        }
        if let Some(area) = &part.scroll {
            self.scrollbar(area);
        }
    }

    /// Filled while the terminal has the keyboard. The letter below it shows through.
    fn block_caret(&mut self, placed: &Placed, part: &TerminalPart, caret: crate::ui::Rect) {
        let colors = self.ui.t.term;
        let place = os_look::Rect::from(caret);
        if !self.is_focused(placed) {
            return self.ui.c.ring(place, [0.0; 4], 1.0, &colors.text.into());
        }
        self.ui.c.rect(place, colors.text);
        let row = part.shown_rows().find(|(_, y)| (*y..*y + part.line_h).contains(&caret.y));
        if let Some((row, y)) = row {
            self.ui.c.clip(place, [0.0; 4]);
            self.letters(part, y, row.range.clone(), row, colors.back);
            self.ui.c.unclip();
        }
    }

    fn letters(
        &mut self,
        part: &TerminalPart,
        y: i32,
        range: std::ops::Range<usize>,
        row: &TerminalRow,
        ink: Rgba,
    ) {
        let line = rect(part.x_of(row, range.start), y as f32, 0.0, part.line_h as f32);
        self.ui.c.label(line, &part.text[range], part.font, ink, 0.0);
    }
}

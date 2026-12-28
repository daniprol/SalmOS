//! A terminal: light letters on a dark ground, with a block as the caret.

use os_core::terminal::{Ink, InkColor};
use os_core::ui::LineStyle;
use os_look::canvas::rect;
use os_look::skin::{Rgba, hex};

use super::Painter;
use crate::ui::layout::{Placed, TerminalPart, TerminalRow};

impl Painter<'_> {
    pub(super) fn terminal(&mut self, placed: &Placed, part: &TerminalPart) {
        let theme = self.ui.theme;
        let colors = theme.term;
        if part.fills_window {
            self.ui.canvas.rect(placed.rect.into(), colors.back);
        } else {
            self.ui.canvas.skin(placed.rect.into(), &theme.list.clone().fill(colors.back));
        }
        for (row, y) in part.shown_rows() {
            let ink = match row.style {
                LineStyle::Output | LineStyle::Command => colors.text,
                LineStyle::Error => colors.error,
                LineStyle::Dim => colors.dim,
            };
            let prompt_end = row.prompt_end.clamp(row.range.start, row.range.end);
            self.letters(part, y, row.range.start..prompt_end, row, colors.prompt);
            let mut at = prompt_end;
            for (range, ink_of_program) in &row.inks {
                self.letters(part, y, at..range.start, row, ink);
                self.colored(part, y, range.clone(), row, ink_of_program);
                at = range.end;
            }
            self.letters(part, y, at..row.range.end, row, ink);
            let start = part.selection.start.max(row.range.start);
            let end = part.selection.end.min(row.range.end);
            if start < end {
                let (left, right) = (part.x_of(row, start).floor(), part.x_of(row, end).ceil());
                let ground = rect(left, y as f32, right - left, part.line_h as f32);
                self.ui.canvas.rect(ground, colors.text);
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

    /// Letters in the colors that a program chose.
    fn colored(
        &mut self,
        part: &TerminalPart,
        y: i32,
        range: std::ops::Range<usize>,
        row: &TerminalRow,
        ink: &Ink,
    ) {
        let colors = self.ui.theme.term;
        let look = |color: InkColor| match color {
            InkColor::Named(number) => colors.ansi[usize::from(number) % colors.ansi.len()],
            InkColor::Rgb(rgb) => hex(rgb),
        };
        let (mut text, mut ground) = (ink.text.map(look), ink.ground.map(look));
        if ink.inverse {
            (text, ground) = (ground.or(Some(colors.back)), text.or(Some(colors.text)));
        }
        if let Some(ground) = ground {
            let (left, right) = (part.x_of(row, range.start), part.x_of(row, range.end));
            let (left, right) = (left.round(), right.round());
            self.ui.canvas.rect(rect(left, y as f32, right - left, part.line_h as f32), ground);
        }
        self.letters(part, y, range, row, text.unwrap_or(colors.text));
    }

    /// Filled while the terminal has the keyboard. The letter below it shows through.
    fn block_caret(&mut self, placed: &Placed, part: &TerminalPart, caret: crate::ui::Rect) {
        let colors = self.ui.theme.term;
        let place = os_look::Rect::from(caret);
        if !self.is_focused(placed) {
            return self.ui.canvas.ring(place, [0.0; 4], 1.0, &colors.text.into());
        }
        self.caret = Some(caret);
        self.ui.canvas.rect(place, colors.text);
        let row = part.shown_rows().find(|(_, y)| (*y..*y + part.line_h).contains(&caret.y));
        if let Some((row, y)) = row {
            self.ui.canvas.clip(place, [0.0; 4]);
            self.letters(part, y, row.range.clone(), row, colors.back);
            self.ui.canvas.unclip();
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
        self.ui.canvas.label(line, &part.text[range], part.font, ink, 0.0);
    }
}

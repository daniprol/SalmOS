//! Text that a person can edit, with its selection and its caret.

use os_look::canvas::rect;
use os_look::skin::Rgba;

use super::Painter;
use crate::ui::layout::{Placed, TextArea};
use crate::ui::view_state::DESKTOP;

impl Painter<'_> {
    pub(super) fn input(&mut self, placed: &Placed, area: &TextArea, hint: &str, plain: bool) {
        let theme = self.ui.theme;
        // The agent box draws the box of its input itself.
        let ink =
            if plain && placed.window != DESKTOP { theme.text } else { theme.field.normal.ink };
        if !plain {
            self.ui.field(placed.rect.into(), self.is_focused(placed));
        }
        self.ui.canvas.clip(area.view.into(), [0.0; 4]);
        self.text_area(area, hint, ink);
        self.ui.canvas.unclip();
        if let Some(scroll) = &area.scroll {
            self.scrollbar(scroll);
        }
    }

    pub(super) fn text_area(&mut self, area: &TextArea, hint: &str, ink: Rgba) {
        let theme = self.ui.theme;
        if area.text.is_empty() {
            // Behind the caret.
            let mut line = os_look::Rect::from(area.line_rect(0));
            line.x += if area.caret.is_some() { 4.0 } else { 0.0 };
            line.w -= 8.0;
            self.ui.canvas.label_cut(line, hint, area.font, theme.dim, 0.0);
        }
        let visible = area.view.y - area.line_h..area.view.bottom();
        for (row, line) in area.lines.iter().enumerate() {
            let place = area.line_rect(row);
            if !visible.contains(&place.y) {
                continue;
            }
            let text = &area.text[line.clone()];
            self.ui.canvas.label(place.into(), text, area.font, ink, 0.0);
            let start = area.selection.start.max(line.start);
            let end = area.selection.end.min(line.end);
            if start < end {
                // The whole line again, but only where it is selected, so that no letter moves.
                let x_at = |at: usize| (area.x + area.length(&area.text[line.start..at])) as f32;
                let (left, right) = (x_at(start), x_at(end));
                let ground = rect(left, place.y as f32, right - left, place.h as f32);
                self.ui.canvas.clip(ground, [0.0; 4]);
                self.ui.canvas.skin(ground, &theme.marked());
                self.ui.canvas.label(place.into(), text, area.font, theme.marked().ink, 0.0);
                self.ui.canvas.unclip();
            }
        }
        if let Some(caret) = area.caret {
            self.caret_at(caret);
        }
    }
}

//! The letters that an input method, such as one for Chinese or Japanese, has not finished. They are not in
//! the text yet, so no widget knows them: they are drawn over it, at the caret.

use os_look::Rect as Place;
use os_look::canvas::rect;
use os_look::skin::Fill;

use super::Painter;
use crate::ui::layout::ScreenLayout;
use crate::ui::rect::Rect;

/// Between the letters and the right edge of their box. On the left there is only its line.
const MARGIN: f32 = 3.0;

impl Painter<'_> {
    /// Draws the caret, and remembers where it is.
    pub(super) fn caret_at(&mut self, caret: Rect) {
        self.caret = Some(caret);
        self.ui.caret(caret.into());
    }

    pub(super) fn composing(&mut self, layout: &ScreenLayout) {
        let text = &self.view.composing;
        let Some(caret) = self.caret.filter(|_| !text.is_empty()) else { return };
        let (theme, caret) = (self.ui.theme, Place::from(caret));
        let w = self.ui.canvas.measure(text, theme.body).ceil() + MARGIN + 1.0;
        // At the right edge it moves to the left, so that its end can always be seen.
        let x = caret.x.min(layout.width as f32 - w);
        let place = rect(x, caret.y - 1.0, w, caret.h + 2.0);
        self.ui.canvas.rect(place, theme.paper());
        self.ui.canvas.ring(place, [0.0; 4], 1.0, &Fill::Solid(theme.line));
        let letters = rect(x + 1.0, place.y, w - MARGIN, place.h);
        self.ui.canvas.label(letters, text, theme.body, theme.text, 0.0);
        let below = rect(letters.x, place.y + place.h - 2.0, letters.w, 1.0);
        self.ui.canvas.rect(below, theme.accent);
    }
}

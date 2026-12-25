//! Text that a person can edit: where its lines, its selection and its caret are.

use std::ops::Range;

use os_core::Theme;

use super::scroll::ScrollArea;
use crate::ui::font::{Face, LETTER, LINE, glyph, text_width, wrap};
use crate::ui::rect::{Rect, centered};
use crate::ui::view_state::Caret;

const CARET_H: i32 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct TextArea {
    pub text: String,
    pub face: Face,
    /// Nothing of the text shows outside of this box.
    pub view: Rect,
    /// The top left corner of the first line, after scrolling.
    pub x: i32,
    pub y: i32,
    /// Byte ranges of `text`.
    pub lines: Vec<Range<usize>>,
    /// Only in the focused input.
    pub caret: Option<Rect>,
    /// The selected bytes. Empty when nothing is selected.
    pub selection: Range<usize>,
    pub scroll: Option<ScrollArea>,
}

impl TextArea {
    /// One line. A long text moves left so that the caret stays in view.
    pub fn single_line(
        text: &str,
        face: Face,
        view: Rect,
        text_x: i32,
        caret: Option<Caret>,
    ) -> Self {
        let whole = 0..text.len();
        let mut area = TextArea {
            text: text.to_string(),
            face,
            view,
            x: text_x,
            y: view.y + centered(view.h, LETTER),
            lines: vec![whole],
            caret: None,
            selection: 0..0,
            scroll: None,
        };
        area.place_caret(caret);
        if let Some(caret) = &mut area.caret {
            let hidden = (caret.right() + 1 - view.right()).max(0);
            caret.x -= hidden;
            area.x -= hidden;
        }
        area
    }

    /// A text editor inside the sunken box `field`. The text wraps. It scrolls to the caret,
    /// unless the wheel moved it away.
    pub fn editor(
        text: &str,
        face: Face,
        field: Rect,
        offset: i32,
        caret: Option<Caret>,
        theme: &Theme,
    ) -> Self {
        let visible_h = field.h - 7;
        let mut view = field.inset(2);
        let mut lines = wrap(face, text, field.w - 12);
        let mut bar = None;
        if lines.len() as i32 * LINE > visible_h {
            let place = ScrollArea::bar_in_field(field, theme);
            lines = wrap(face, text, field.w - 12 - place.w);
            view.w = (view.w - place.w).max(0);
            bar = Some(place);
        }
        let content_h = lines.len() as i32 * LINE;
        let mut area = TextArea {
            text: text.to_string(),
            face,
            view,
            x: field.x + 5,
            y: field.y + 5,
            lines,
            caret: None,
            selection: 0..0,
            scroll: None,
        };
        area.place_caret(caret);
        let Some(bar) = bar else { return area };

        let mut offset = offset;
        if let (Some(place), Some(caret)) = (area.caret, caret)
            && !caret.scrolled_away
        {
            let line_top = place.y + 1 - area.y;
            offset = offset.min(line_top).max(line_top + LINE - visible_h);
        }
        let scroll = ScrollArea::new(field, bar, content_h, visible_h, offset, theme);
        area.y -= scroll.offset;
        if let Some(caret) = &mut area.caret {
            caret.y -= scroll.offset;
        }
        area.scroll = Some(scroll);
        area
    }

    fn place_caret(&mut self, caret: Option<Caret>) {
        let Some(caret) = caret else { return };
        let (at, anchor) = (self.byte_at(caret.position), self.byte_at(caret.anchor));
        self.selection = at.min(anchor)..at.max(anchor);
        let row = self.lines.iter().rposition(|line| line.start <= at).unwrap_or(0);
        let line = self.lines[row].clone();
        let before = &self.text[line.start..at.min(line.end)];
        // In the gap between two letters, or a little to the right of the last one.
        let nudge = if at >= line.end && !before.is_empty() { 1 } else { -1 };
        self.caret = Some(Rect::new(
            self.x + text_width(self.face, before) + nudge,
            self.y + row as i32 * LINE - 1,
            1,
            CARET_H,
        ));
    }

    fn byte_at(&self, position: usize) -> usize {
        self.text.char_indices().nth(position).map_or(self.text.len(), |(at, _)| at)
    }

    /// The caret position closest to a point: for clicks, for dragging a selection, and for the
    /// up and down keys (one [`LINE`] above or below the caret).
    pub fn position_at(&self, x: i32, y: i32) -> usize {
        let last = self.lines.len() as i32 - 1;
        let row = (y - self.y).div_euclid(LINE).clamp(0, last.max(0));
        let Some(line) = self.lines.get(row as usize) else { return 0 };
        let mut letter_x = self.x;
        let mut position = self.text[..line.start].chars().count();
        for ch in self.text[line.clone()].chars() {
            let advance = glyph(self.face, ch).advance;
            if x < letter_x + advance / 2 {
                break;
            }
            letter_x += advance;
            position += 1;
        }
        position
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Themes;

    fn editor(text: &str, h: i32, position: usize) -> TextArea {
        let caret = Some(Caret { position, anchor: position, scrolled_away: false });
        let themes = Themes::built_in();
        let field = Rect::new(0, 0, 100, h);
        TextArea::editor(text, Face::Mono, field, 0, caret, themes.find("win95"))
    }

    #[test]
    fn clicking_where_the_caret_is_gives_its_position_back() {
        let text = "one two three four\nfívé\n\nsix";
        for position in 0..=text.chars().count() {
            let area = editor(text, 100, position);
            let caret = area.caret.unwrap();
            assert_eq!(area.position_at(caret.x, caret.y + 5), position, "at {position}");
        }
    }

    #[test]
    fn a_long_line_moves_left_to_show_the_caret() {
        let view = Rect::new(0, 0, 60, 14);
        let caret = |position| Some(Caret { position, ..Caret::default() });
        let text = "a line that is much too long";
        let end = TextArea::single_line(text, Face::Mono, view, 3, caret(99));
        assert!(end.x < 0);
        assert!(view.contains(end.caret.unwrap().x, 5));
        assert_eq!(TextArea::single_line(text, Face::Mono, view, 3, caret(0)).x, 3);
    }

    #[test]
    fn an_editor_scrolls_to_the_caret_until_the_wheel_is_used() {
        let text = "1\n2\n3\n4\n5\n6\n7\n8";
        let area = editor(text, 40, 99);
        assert!(area.view.contains(area.caret.unwrap().x, area.caret.unwrap().bottom() - 1));
        assert_eq!(area.scroll.unwrap().offset, 8 * LINE - 33);

        let caret = Some(Caret { position: 99, anchor: 99, scrolled_away: true });
        let field = Rect::new(0, 0, 100, 40);
        let themes = Themes::built_in();
        let area = TextArea::editor(text, Face::Mono, field, 5, caret, themes.find("win95"));
        assert_eq!(area.scroll.unwrap().offset, 5);
    }
}

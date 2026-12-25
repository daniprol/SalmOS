//! Text that a person can edit: where its lines, its selection and its caret are.

use std::ops::Range;

use os_core::Theme;

use super::scroll::ScrollArea;
use super::size::line_height;
use crate::ui::font::{Face, LETTER, advance, text_length, wrap};
use crate::ui::rect::{Rect, centered};
use crate::ui::themes::is_smooth;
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
    pub line_h: i32,
    /// Byte ranges of `text`.
    pub lines: Vec<Range<usize>>,
    /// Only in the focused input.
    pub caret: Option<Rect>,
    /// The selected bytes. Empty when nothing is selected.
    pub selection: Range<usize>,
    pub scroll: Option<ScrollArea>,
}

impl TextArea {
    /// One line in the sunken box `field`, of which `view` is free for text. A long text moves
    /// left so that the caret stays in view.
    pub fn single_line(
        text: &str,
        field: Rect,
        view: Rect,
        caret: Option<Caret>,
        theme: &Theme,
    ) -> Self {
        let whole = 0..text.len();
        let mut area = TextArea {
            text: text.to_string(),
            face: theme.body_font.into(),
            view,
            x: field.x + text_inset(theme).0,
            y: view.y + centered(view.h, LETTER),
            line_h: line_height(theme),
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
        field: Rect,
        offset: i32,
        caret: Option<Caret>,
        theme: &Theme,
    ) -> Self {
        let (face, line_h) = (Face::from(theme.body_font), line_height(theme));
        let (inset_x, inset_y) = text_inset(theme);
        let visible_h = field.h - 7;
        let text_w = editor_text_width(field.w, theme);
        let mut view = field.inset(2);
        let mut lines = wrap(face, text, text_w);
        let mut bar = None;
        if lines.len() as i32 * line_h > visible_h {
            let place = ScrollArea::bar_in_field(field, theme);
            lines = wrap(face, text, text_w - place.w);
            view.w = (view.w - place.w).max(0);
            bar = Some(place);
        }
        let content_h = lines.len() as i32 * line_h;
        let mut area = TextArea {
            text: text.to_string(),
            face,
            view,
            x: field.x + inset_x,
            y: field.y + inset_y,
            line_h,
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
            offset = offset.min(line_top).max(line_top + line_h - visible_h);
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
        let nudge = match (before.is_empty(), self.face.is_outline()) {
            (true, _) => -1,
            (false, true) => 0,
            (false, false) => {
                if at >= line.end {
                    1
                } else {
                    -1
                }
            }
        };
        self.caret = Some(Rect::new(
            self.x + text_length(self.face, before).round() as i32 + nudge,
            self.y + row as i32 * self.line_h - 1,
            1,
            CARET_H,
        ));
    }

    fn byte_at(&self, position: usize) -> usize {
        self.text.char_indices().nth(position).map_or(self.text.len(), |(at, _)| at)
    }

    /// The caret position closest to a point: for clicks, for dragging a selection, and for the
    /// up and down keys (one `line_h` above or below the caret).
    pub fn position_at(&self, x: i32, y: i32) -> usize {
        let last = self.lines.len() as i32 - 1;
        let row = (y - self.y).div_euclid(self.line_h).clamp(0, last.max(0));
        let Some(line) = self.lines.get(row as usize) else { return 0 };
        let mut letter_x = self.x as f32;
        let mut position = self.text[..line.start].chars().count();
        for ch in self.text[line.clone()].chars() {
            let advance = advance(self.face, ch);
            if (x as f32) < letter_x + advance / 2.0 {
                break;
            }
            letter_x += advance;
            position += 1;
        }
        position
    }
}

/// The width of the lines in an editor that is `width` pixels wide and does not scroll.
pub fn editor_text_width(width: i32, theme: &Theme) -> i32 {
    width - text_inset(theme).0 * 2 - 2
}

/// The space between the edge of an input and its text.
fn text_inset(theme: &Theme) -> (i32, i32) {
    if is_smooth(theme) { (7, 6) } else { (5, 5) }
}

#[cfg(test)]
mod tests {
    use os_core::theme::Font;

    use super::*;
    use crate::ui::Themes;

    /// A theme with a pixel font of even width, and one with an outline font.
    fn mono_and_sans() -> [Theme; 2] {
        let themes = Themes::built_in();
        let mut mono = themes.find("win95").clone();
        mono.body_font = Font::Cell;
        [mono, themes.find("salmon").clone()]
    }

    fn caret(position: usize) -> Option<Caret> {
        Some(Caret { position, anchor: position, scrolled_away: false })
    }

    #[test]
    fn clicking_where_the_caret_is_gives_its_position_back() {
        let text = "one two three four\nfívé\n\nsix";
        for theme in mono_and_sans() {
            let field = Rect::new(0, 0, 130, 100);
            for position in 0..=text.chars().count() {
                let area = TextArea::editor(text, field, 0, caret(position), &theme);
                let caret = area.caret.unwrap();
                assert_eq!(area.position_at(caret.x, caret.y + 5), position, "at {position}");
            }
        }
    }

    #[test]
    fn a_long_line_moves_left_to_show_the_caret() {
        let field = Rect::new(0, 0, 64, 18);
        let text = "a line that is much too long";
        for theme in mono_and_sans() {
            let line = |position| {
                TextArea::single_line(text, field, field.inset(2), caret(position), &theme)
            };
            let end = line(99);
            assert!(end.x < 0);
            assert!(end.view.contains(end.caret.unwrap().x, 5));
            assert_eq!(line(0).x, text_inset(&theme).0);
        }
    }

    #[test]
    fn an_editor_scrolls_to_the_caret_until_the_wheel_is_used() {
        let text = "1\n2\n3\n4\n5\n6\n7\n8";
        let field = Rect::new(0, 0, 100, 40);
        for theme in mono_and_sans() {
            let area = TextArea::editor(text, field, 0, caret(99), &theme);
            let end = area.caret.unwrap();
            assert!(area.view.contains(end.x, end.bottom() - 1));
            assert_eq!(area.scroll.unwrap().offset, 8 * i32::from(theme.line_h) - 33);

            let away = Some(Caret { position: 99, anchor: 99, scrolled_away: true });
            let area = TextArea::editor(text, field, 5, away, &theme);
            assert_eq!(area.scroll.unwrap().offset, 5);
        }
    }
}

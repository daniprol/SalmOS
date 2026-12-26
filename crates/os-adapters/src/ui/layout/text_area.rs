//! Text that a person can edit: where its lines, its selection and its caret are.

use std::ops::Range;

use os_core::TextStyle;
use os_look::Theme;

use super::scroll::ScrollArea;
use super::size::{line_height, text_font};
use crate::ui::font::{Font, closest_letter, text_length, wrap};
use crate::ui::rect::{Rect, centered, px};
use crate::ui::view_state::Caret;

/// Above the first and below the last line of an editor in a box.
const EDITOR_TOP: f32 = 7.0;

/// How the text of an input looks, and how far it is from the edges.
#[derive(Debug, Clone, Copy)]
pub struct Lettering {
    font: Font,
    line_h: i32,
    /// Before the first letter and above the first line.
    inset: (i32, i32),
    /// The width of the frame, which no text covers.
    pub edge: i32,
}

impl Lettering {
    /// In the box of an input.
    pub fn in_box(theme: &Theme, style: TextStyle) -> Self {
        let inset = (
            px(theme.field_pad + theme.field.normal.border.0.min(1.0)),
            px(theme.space(EDITOR_TOP)),
        );
        Lettering { edge: 2, ..Lettering::plain(theme, style, inset) }
    }

    /// Without a box.
    pub fn plain(theme: &Theme, style: TextStyle, inset: (i32, i32)) -> Self {
        let line_h = line_height(theme, style);
        Lettering { font: text_font(theme, style), line_h, inset, edge: 0 }
    }

    /// For an input among other widgets.
    pub fn of_input(theme: &Theme, style: TextStyle, plain: bool) -> Self {
        if plain { Lettering::plain(theme, style, (0, 0)) } else { Lettering::in_box(theme, style) }
    }

    /// The height of an editor that shows this many lines.
    pub fn height(&self, lines: i32) -> i32 {
        lines * self.line_h + self.inset.1 * 2
    }

    /// The width of the lines in an editor that is `width` pixels wide and does not scroll.
    pub fn text_width(&self, width: i32) -> i32 {
        width - self.inset.0 * 2 - 1
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextArea {
    pub text: String,
    pub font: Font,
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
    /// One line in `field`, of which `view` is free for text. A long text moves left so that the
    /// caret stays in view.
    pub fn with_one_line(
        text: &str,
        field: Rect,
        view: Rect,
        caret: Option<Caret>,
        look: Lettering,
    ) -> Self {
        let whole = 0..text.len();
        let mut area = TextArea {
            text: text.to_string(),
            font: look.font,
            view,
            x: field.x + look.inset.0,
            y: view.y + centered(view.h, look.line_h),
            line_h: look.line_h,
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

    /// A text editor in `field`. The text wraps. It scrolls to the caret, unless the wheel moved it
    /// away.
    pub fn with_lines(
        text: &str,
        field: Rect,
        offset: i32,
        caret: Option<Caret>,
        look: Lettering,
        theme: &Theme,
    ) -> Self {
        let Lettering { font, line_h, inset, .. } = look;
        let visible_h = field.h - inset.1 * 2;
        let text_w = look.text_width(field.w);
        let mut view = field.inset(look.edge);
        let mut lines = wrap(font, text, text_w);
        let mut bar = None;
        if lines.len() as i32 * line_h > visible_h {
            let place = ScrollArea::bar_at_edge(field, look.edge, theme);
            // The bar may use the space that is there anyway.
            let missing = (place.w + 4 - inset.0).max(0);
            lines = wrap(font, text, text_w - missing);
            view.w = (view.w - place.w).max(0);
            bar = Some(place);
        }
        let content_h = lines.len() as i32 * line_h;
        let mut area = TextArea {
            text: text.to_string(),
            font,
            view,
            x: field.x + inset.0,
            y: field.y + inset.1,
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
            let line_top = (place.y - area.y).div_euclid(line_h) * line_h;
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
        let h = px(self.font.size * 1.25).min(self.line_h);
        self.caret = Some(Rect::new(
            self.x + self.length(&self.text[line.start..at.min(line.end)]),
            self.y + row as i32 * self.line_h + centered(self.line_h, h),
            1,
            h,
        ));
    }

    /// The width of a text as it is drawn here.
    pub fn length(&self, text: &str) -> i32 {
        px(text_length(self.font, text))
    }

    /// The box of a line, as wide as the space there is.
    pub fn line_rect(&self, row: usize) -> Rect {
        let y = self.y + row as i32 * self.line_h;
        Rect::new(self.x, y, self.view.right() - self.x, self.line_h)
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
        let at =
            closest_letter(self.font, &self.text[line.clone()], x.saturating_sub(self.x) as f32);
        self.text[..line.start + at].chars().count()
    }
}

/// The width of the lines in an editor in a box that does not scroll.
pub fn editor_text_width(width: i32, theme: &Theme) -> i32 {
    Lettering::in_box(theme, TextStyle::Normal).text_width(width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Themes;

    /// A theme with a pixel font, and one with an outline font.
    fn two_themes() -> [Theme; 2] {
        ["win95", "shadcn"].map(|id| (*Themes::built_in().find(id)).clone())
    }

    fn caret(position: usize) -> Option<Caret> {
        Some(Caret { position, anchor: position, scrolled_away: false })
    }

    fn editor(text: &str, field: Rect, offset: i32, caret: Option<Caret>, t: &Theme) -> TextArea {
        TextArea::with_lines(text, field, offset, caret, look(t), t)
    }

    fn look(theme: &Theme) -> Lettering {
        Lettering::in_box(theme, TextStyle::Normal)
    }

    #[test]
    fn clicking_where_the_caret_is_gives_its_position_back() {
        let text = "one two three four\nfívé\n\nsix";
        for theme in two_themes() {
            let field = Rect::new(0, 0, 130, 200);
            for position in 0..=text.chars().count() {
                let area = editor(text, field, 0, caret(position), &theme);
                let caret = area.caret.unwrap();
                assert_eq!(area.position_at(caret.x, caret.y + 5), position, "at {position}");
            }
        }
    }

    #[test]
    fn a_long_line_moves_left_to_show_the_caret() {
        let field = Rect::new(0, 0, 120, 32);
        let text = "a line that is much too long for this";
        for theme in two_themes() {
            let line = |position| {
                TextArea::with_one_line(text, field, field.inset(2), caret(position), look(&theme))
            };
            let end = line(99);
            assert!(end.x < 0);
            assert!(end.view.contains(end.caret.unwrap().x, 5));
            assert_eq!(line(0).x, look(&theme).inset.0);
        }
    }

    #[test]
    fn an_editor_scrolls_to_the_caret_until_the_wheel_is_used() {
        let text = "1\n2\n3\n4\n5\n6\n7\n8";
        for theme in two_themes() {
            let field = Rect::new(0, 0, 100, look(&theme).height(3));
            let area = editor(text, field, 0, caret(99), &theme);
            let end = area.caret.unwrap();
            assert!(area.view.contains(end.x, end.bottom() - 1));
            assert_eq!(area.scroll.unwrap().offset, 5 * area.line_h);

            let away = Some(Caret { position: 99, anchor: 99, scrolled_away: true });
            let area = editor(text, field, 5, away, &theme);
            assert_eq!(area.scroll.unwrap().offset, 5);
        }
    }
}

//! Texts and links.

use std::ops::Range;

use os_core::{TextAlign, TextStyle, Tone};
use os_look::canvas::rect;
use os_look::skin::Rgba;

use super::Painter;
use crate::ui::layout::{
    Fragment, Placed, Surface, error_padding, line_height, text_font, tone_look,
};

impl Painter<'_> {
    pub(super) fn text(
        &mut self,
        placed: &Placed,
        lines: &[Range<usize>],
        content: &str,
        (style, tone): (TextStyle, Tone),
        align: TextAlign,
    ) {
        let theme = self.ui.theme;
        let (font, line_h) = (text_font(theme, style), line_height(theme, style) as f32);
        let ink = match (style, tone_look(tone, theme)) {
            (TextStyle::Error, _) => self.ui.problem(placed.rect.into()),
            (_, Some(look)) => theme.tone_ink(&look),
            (TextStyle::Dim, _) => self.dim_ink(placed),
            _ => self.ink(placed),
        };
        let (aside, above) = error_padding(style);
        let (x, y) = ((placed.rect.x + aside) as f32, (placed.rect.y + above) as f32);
        let w = (placed.rect.w - aside * 2) as f32;
        let align = if align == TextAlign::Right { 1.0 } else { 0.0 };
        for (line, row) in lines.iter().zip(0..) {
            let y = y + row as f32 * line_h;
            // Long texts scroll, and most of their lines don't show.
            if y + line_h < placed.clip.y as f32 {
                continue;
            }
            if y > placed.clip.bottom() as f32 {
                break;
            }
            let (room, words) = (rect(x, y, w, line_h), &content[line.clone()]);
            match placed.surface {
                Surface::Tools => self.ui.canvas.label_cut(room, words, font, ink, align),
                _ => drop(self.ui.canvas.label(room, words, font, ink, align)),
            }
        }
    }

    /// A text that goes on in the next line of a `Flow`.
    pub(super) fn fragments(
        &mut self,
        placed: &Placed,
        pieces: &[Fragment],
        content: &str,
        (style, tone): (TextStyle, Tone),
    ) {
        let ink = match tone_look(tone, self.ui.theme) {
            Some(look) => self.ui.theme.tone_ink(&look),
            None if style == TextStyle::Dim => self.dim_ink(placed),
            None => self.ink(placed),
        };
        self.write(pieces, content, style, ink);
    }

    /// Links are underlined, so that they can be told apart without colors too.
    pub(super) fn link(
        &mut self,
        placed: &Placed,
        pieces: &[Fragment],
        label: &str,
        style: TextStyle,
    ) {
        let link = self.ui.theme.link;
        self.write(pieces, label, style, link);
        let line = if self.is_hovered(placed) { link } else { link.alpha(45) };
        for Fragment { rect: piece, .. } in pieces {
            let below = (piece.y + piece.h - 3) as f32;
            self.ui.canvas.rect(rect(piece.x as f32, below, piece.w as f32, 1.0), line);
            if self.is_focused(placed) {
                self.ui.focus(piece.inset(-1).into(), 3.0);
            }
        }
    }

    fn write(&mut self, pieces: &[Fragment], text: &str, style: TextStyle, ink: Rgba) {
        let font = text_font(self.ui.theme, style);
        for Fragment { rect, range } in pieces {
            self.ui.canvas.label((*rect).into(), &text[range.clone()], font, ink, 0.0);
        }
    }
}

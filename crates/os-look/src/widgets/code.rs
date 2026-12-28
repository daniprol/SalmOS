//! The colors of code, and the ground of the lines that somebody works in.
//!
//! No theme lists these colors. Each is made from one hue and from the paper of the theme, so that code can be
//! read in all of them, also in those that people make.

use vello_cpu::kurbo::BezPath;

use super::*;
use crate::skin::*;
use crate::theme::*;

/// What letters are in a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Keyword,
    Type,
    Function,
    Words,
    Number,
    Name,
}

impl Theme {
    pub fn token_ink(&self, token: Token) -> Rgba {
        self.readable(match token {
            Token::Keyword => hex(0xa02fc4),
            Token::Type => hex(0x0b7f8c),
            Token::Function => hex(0x2563d8),
            Token::Words => hex(0x2c8237),
            Token::Number => hex(0xb8580b),
            Token::Name => hex(0xb0304e),
        })
    }

    /// Behind words that a search found.
    pub fn found_ground(&self) -> Rgba {
        self.paper().mix(hex(0xf5b400), 0.45)
    }

    /// Behind words that somebody has written a comment about.
    pub fn commented_ground(&self) -> Rgba {
        self.paper().mix(hex(0xb04fd0), 0.18)
    }

    /// Behind the line with the caret.
    pub fn line_ground(&self) -> Rgba {
        self.paper().mix(self.dim, 0.09)
    }
}

impl Ui<'_> {
    /// Dots below letters: something is wrong with them. A line can be a style of the text.
    pub fn dots_under_letters(&mut self, r: Rect, ink: Rgba) {
        let size = self.canvas.hair(2.0);
        let count = (r.w / (2.0 * size)).ceil() as usize;
        for index in 0..count {
            let x = r.x + index as f32 * 2.0 * size;
            self.canvas.rect(rect(x, r.bottom() - 3.0, size, size), ink);
        }
    }

    /// A thin line below letters, such as those of a link.
    pub fn under_letters(&mut self, r: Rect, ink: Rgba) {
        let h = self.canvas.hair(self.theme.line_w());
        self.canvas.rect(rect(r.x, r.bottom() - 3.0, r.w, h), ink);
    }

    /// The colored corner of something with a note on it, at its top right.
    pub fn folded_corner(&mut self, r: Rect, ink: Rgba) {
        let mut path = BezPath::new();
        path.move_to((0.0, 0.0));
        path.line_to((1.0, 0.0));
        path.line_to((1.0, 1.0));
        path.close_path();
        self.canvas.path(&path, r.x, r.y, r.w, &Fill::Solid(ink));
    }

    /// A thin line through letters.
    pub fn through_letters(&mut self, r: Rect, ink: Rgba) {
        let h = self.canvas.hair(self.theme.line_w());
        self.canvas.rect(rect(r.x, r.y + r.h * 0.55, r.w, h), ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_can_be_read_in_every_theme() {
        use Token::*;
        for theme in crate::theme::all() {
            for token in [Keyword, Type, Function, Words, Number, Name] {
                let ink = theme.token_ink(token);
                let contrast = contrast(ink, theme.paper());
                assert!(contrast >= 4.5, "{token:?} in {}: {contrast}", theme.id);
            }
        }
    }
}

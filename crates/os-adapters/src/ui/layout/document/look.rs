//! How the kinds of lines look: code in rows of the same height, and a page with headings and lists.

use os_core::{DocumentLook, Line, LineKind, MarkLook, TextStyle};
use os_look::Theme;

use crate::ui::font::Font;
use crate::ui::layout::size::{line_height, text_font};
use crate::ui::rect::px;

/// The widest lines of a page that are comfortable to read.
const PAGE_W: f32 = 720.0;
/// How far the lines of a list and of a quote are moved to the right.
const INDENT: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineLook {
    pub font: Font,
    strong: Font,
    mono: Font,
    pub row_h: i32,
    /// The space above the first row.
    pub above: i32,
    pub indent: i32,
}

impl LineLook {
    pub fn of(line: Option<&Line>, look: DocumentLook, theme: &Theme) -> Self {
        let mono = theme.mono;
        let text = |style, row_h: f32| LineLook {
            font: text_font(theme, style),
            strong: theme.strong,
            mono,
            row_h: px(line_height(theme, style) as f32 * row_h).max(1),
            above: 0,
            indent: 0,
        };
        let kind = line.map(|line| line.kind).unwrap_or_default();
        match (look, kind) {
            (DocumentLook::Code, _) => text(TextStyle::Mono, 1.0),
            (DocumentLook::Table, _) => text(TextStyle::Normal, 1.35),
            (DocumentLook::Page, LineKind::Heading(level)) => {
                let font = theme.heading;
                let larger = [1.7, 1.35, 1.15].get(usize::from(level.max(1)) - 1).unwrap_or(&1.0);
                let font = font.size(font.size * larger);
                let row_h = px(theme.line_of(font) * 1.1).max(1);
                LineLook {
                    font,
                    strong: font,
                    row_h,
                    above: row_h / 2,
                    ..text(TextStyle::Heading, 1.0)
                }
            }
            (DocumentLook::Page, LineKind::Code) => {
                LineLook { indent: px(INDENT / 2.0), ..text(TextStyle::Mono, 1.0) }
            }
            (DocumentLook::Page, LineKind::Bullet | LineKind::Numbered | LineKind::Quote) => {
                LineLook { indent: px(INDENT), ..text(TextStyle::Normal, 1.15) }
            }
            (DocumentLook::Page, LineKind::Plain) => text(TextStyle::Normal, 1.15),
        }
    }

    pub fn font_of(&self, looks: &[MarkLook]) -> Font {
        if looks.contains(&MarkLook::Code) {
            self.mono
        } else if looks.contains(&MarkLook::Bold) {
            self.strong
        } else {
            self.font
        }
    }
}

/// The width of the text on a page that has `room`.
pub fn page_width(room: i32, theme: &Theme) -> i32 {
    room.min(px(PAGE_W * theme.sizes.text.max(1.0)))
}

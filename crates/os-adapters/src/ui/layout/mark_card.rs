//! What the menu of a mark says above its items: why to look at it, what was there before, and where it is from.

use os_core::{AgentMark, MarkKind, MarkSource, TextStyle, tr, tr_with};
use os_look::Theme;
use os_look::text::shorten;

use super::size::{line_height, text_font, text_lines};
use crate::ui::rect::{Rect, px};

const WIDTH: f32 = 300.0;
const PAD: i32 = 12;
/// Between two of its texts.
const GAP: i32 = 6;
const MAX_LINES: usize = 5;

/// The lines, from the top.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarkCard {
    pub lines: Vec<CardLine>,
    pub h: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CardLine {
    pub rect: Rect,
    pub words: String,
    pub style: TextStyle,
}

impl MarkCard {
    /// `None` for what only is new: the person sees that already.
    pub fn new(mark: &AgentMark, theme: &Theme) -> Option<MarkCard> {
        let mut card = MarkCard { lines: Vec::new(), h: PAD };
        if let Some(doubt) = &mark.doubt {
            card.add(doubt, TextStyle::Strong, theme);
        }
        match &mark.kind {
            MarkKind::New => {}
            MarkKind::Note { words } => card.add(words, TextStyle::Normal, theme),
            MarkKind::Changed { old } if old.trim().is_empty() => {
                card.add(tr("It was empty"), TextStyle::Dim, theme);
            }
            MarkKind::Changed { old } | MarkKind::Gone { old } => {
                card.add(tr("Before:"), TextStyle::Dim, theme);
                card.h -= GAP;
                card.add(old, TextStyle::Normal, theme);
            }
        }
        if let Some(source) = &mark.source {
            card.add(&said_at(source), TextStyle::Dim, theme);
            if !source.words.is_empty() {
                card.h -= GAP;
                card.add(&format!("“{}”", source.words), TextStyle::Normal, theme);
            }
        }
        card.h += PAD - GAP;
        (!card.lines.is_empty()).then_some(card)
    }

    pub fn width(theme: &Theme) -> i32 {
        px(WIDTH * theme.sizes.text.max(1.0))
    }

    fn add(&mut self, text: &str, style: TextStyle, theme: &Theme) {
        let (w, h) = (Self::width(theme) - PAD * 2, line_height(theme, style));
        let text = text.trim();
        let rows = text_lines(theme, text, style, w);
        for (index, row) in rows.iter().take(MAX_LINES).enumerate() {
            let is_cut = index + 1 == MAX_LINES && rows.len() > MAX_LINES;
            // The rest is wider than the line, so it ends with a sign that there is more.
            let words = if is_cut { &text[row.start..] } else { &text[row.clone()] };
            let words = words.split('\n').next().unwrap_or_default();
            let words = shorten(words, text_font(theme, style), w as f32).trim_end().to_string();
            self.lines.push(CardLine { rect: Rect::new(PAD, self.h, w, h), words, style });
            self.h += h;
        }
        self.h += GAP;
    }

    /// With the corner of the menu here.
    pub fn at(mut self, x: i32, y: i32) -> MarkCard {
        for line in &mut self.lines {
            (line.rect.x, line.rect.y) = (line.rect.x + x, line.rect.y + y);
        }
        self
    }
}

fn said_at(source: &MarkSource) -> String {
    let name = file_name(&source.path);
    match source.page {
        Some(page) => tr_with("In {file}, page {page}:", &[("file", &name), ("page", &page)]),
        None => tr_with("In {file}:", &[("file", &name)]),
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

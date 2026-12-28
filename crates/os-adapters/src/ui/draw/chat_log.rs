//! A conversation. Every person has a color, and what is for the person at this computer has a
//! ground of its own.

use os_core::ui::{ChatKind, ChatLine, MarkLook};
use os_look::canvas::rect;
use os_look::skin::Rgba;

use super::Painter;
use crate::ui::layout::chat_log::GAP;
use crate::ui::layout::{ChatPart, ChatRow, Placed};

impl Painter<'_> {
    pub(super) fn chat_log(&mut self, placed: &Placed, part: &ChatPart, lines: &[ChatLine]) {
        let theme = self.ui.theme;
        self.ui.canvas.clip(placed.rect.into(), [0.0; 4]);
        for row in part.shown_rows() {
            let Some(line) = lines.get(row.line) else { continue };
            if line.kind == ChatKind::Divider {
                self.chat_divider(part, row, &line.text, line.calls);
                continue;
            }
            if line.calls {
                let (x, w) = (part.view.x as f32, part.view.w as f32);
                let ground = rect(x, row.y as f32 - 1.0, w, part.line_h as f32 + 2.0);
                self.ui.called(ground);
            }
            if !row.head.is_empty() {
                self.chat_head(part, row, line);
            }
            let ink = match line.kind {
                ChatKind::Said => theme.text,
                ChatKind::Did => theme.name_ink(line.tone),
                ChatKind::Notice | ChatKind::News | ChatKind::Divider => theme.dim,
                ChatKind::Problem => theme.warning_ink(),
            };
            self.chat_words(part, row, ink);
            let start = part.selection.start.max(row.words.start);
            let end = part.selection.end.min(row.words.end);
            if start < end {
                let (left, right) = (part.x_of(row, start).floor(), part.x_of(row, end).ceil());
                let ground = rect(left, row.y as f32, right - left, part.line_h as f32);
                self.ui.canvas.skin(ground, &theme.marked());
                self.chat_letters(part, row, start..end, theme.marked().ink);
            }
        }
        self.ui.canvas.unclip();
        if let Some(area) = &part.scroll {
            self.scrollbar(area);
        }
    }

    fn chat_head(&mut self, part: &ChatPart, row: &ChatRow, line: &ChatLine) {
        let theme = self.ui.theme;
        let (y, h) = (row.y as f32, part.line_h as f32);
        let is_selected = (part.selection.start..part.selection.end).contains(&row.head.start);
        if is_selected {
            let ground = rect(part.time_x as f32, y, (part.words_x - part.time_x) as f32, h);
            self.ui.canvas.skin(ground, &theme.marked());
        }
        let ink = |ink: Rgba| if is_selected { theme.marked().ink } else { ink };
        let time = rect(part.time_x as f32, y, 0.0, h);
        self.ui.canvas.label(time, &line.time, theme.small, ink(theme.dim), 0.0);
        let names_w = (part.words_x - part.names_x - GAP).max(0) as f32;
        let names = rect(part.names_x as f32, y, names_w, h);
        self.ui.canvas.label_cut(
            names,
            &line.who,
            theme.strong,
            ink(theme.name_ink(line.tone)),
            1.0,
        );
    }

    fn chat_words(&mut self, part: &ChatPart, row: &ChatRow, ink: Rgba) {
        let link = self.ui.theme.link;
        let mut at = row.words.start;
        for (range, look) in &row.marks {
            // Marks can lie over each other. The first one wins.
            let range = range.start.max(at)..range.end.max(at);
            self.chat_letters(part, row, at..range.start, ink);
            match look {
                MarkLook::Strong => {
                    // Twice, because bold letters are wider and would not fit where these do.
                    self.chat_letters(part, row, range.clone(), ink);
                    let x = part.x_of(row, range.start) + 0.6;
                    let line = rect(x, row.y as f32, 0.0, part.line_h as f32);
                    self.ui.canvas.label(line, &part.text[range.clone()], part.font, ink, 0.0);
                }
                MarkLook::Link => {
                    self.chat_letters(part, row, range.clone(), link);
                    let (left, right) = (part.x_of(row, range.start), part.x_of(row, range.end));
                    let y = (row.y + part.line_h - 3) as f32;
                    self.ui.canvas.rect(rect(left, y, right - left, 1.0), link.alpha(50));
                }
            }
            at = range.end;
        }
        self.chat_letters(part, row, at..row.words.end, ink);
    }

    fn chat_letters(
        &mut self,
        part: &ChatPart,
        row: &ChatRow,
        range: std::ops::Range<usize>,
        ink: Rgba,
    ) {
        let line = rect(part.x_of(row, range.start), row.y as f32, 0.0, part.line_h as f32);
        self.ui.canvas.label(line, &part.text[range], part.font, ink, 0.0);
    }

    /// Words in the middle of a line, such as a date. One that `calls` is where the new things start.
    fn chat_divider(&mut self, part: &ChatPart, row: &ChatRow, words: &str, calls: bool) {
        let theme = self.ui.theme;
        let ink = if calls { theme.accent } else { theme.dim };
        let right = part.scroll.as_ref().map_or(part.view.right(), |area| area.bar.x);
        let (x, w) = (part.time_x as f32, (right - part.time_x * 2 + part.view.x) as f32);
        let place = rect(x, row.y as f32, w, part.line_h as f32);
        let words_w = self.ui.canvas.measure(words, theme.small);
        let middle = (place.y + place.h / 2.0).round();
        let side = ((w - words_w) / 2.0 - 10.0).max(0.0);
        self.ui.canvas.rect(rect(x, middle, side, 1.0), if calls { ink } else { theme.line });
        let line = rect(x + w - side, middle, side, 1.0);
        self.ui.canvas.rect(line, if calls { ink } else { theme.line });
        self.ui.canvas.label(place, words, theme.small, ink, 0.5);
    }
}

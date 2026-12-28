//! The rows of a feed, such as the letters in a mailbox.

use std::borrow::Cow;

use os_core::ui::FeedRow;
use os_core::{UiNode, tr};

use super::Painter;
use crate::ui::font::text_width;
use crate::ui::icons::sign;
use crate::ui::layout::feed::{FeedLine, FeedPart, FeedSpot};
use crate::ui::layout::{Placed, Surface};
use crate::ui::rect::{Rect, centered};

/// Between the line of a row and the start of its text.
const BETWEEN: i32 = 8;
/// With less room than this, the start of the text is left out.
const LEAST_START: i32 = 28;
const BAR_H: i32 = 8;
/// Texts are cut at the edge of their row anyway. Only so many letters are looked at.
const MOST_LETTERS: usize = 400;

/// How a row is drawn.
#[derive(Clone, Copy)]
struct RowState {
    is_selected: bool,
    /// What the mouse is on in this row.
    spot: Option<FeedSpot>,
}

impl Painter<'_> {
    pub(super) fn feed(&mut self, placed: &Placed, part: &FeedPart) {
        let UiNode::Feed { rows, selected_index, .. } = &*placed.node else { return };
        let is_focused = self.is_focused(placed);
        let theme = self.ui.theme;
        if !matches!(placed.surface, Surface::Page | Surface::Side) {
            self.ui.canvas.skin(placed.rect.into(), &theme.list);
            if is_focused && !theme.is_classic() {
                self.ui.focus(placed.rect.into(), theme.list.radius[0]);
            }
        }
        let hovered = self.view.hovered_item.filter(|_| self.is_hovered(placed));
        let state_of = |index: usize| RowState {
            is_selected: *selected_index == Some(index),
            spot: self.view.hovered_spot.filter(|_| hovered == Some(index)),
        };
        let states: Vec<_> = part.lines.iter().map(|line| state_of(line.index)).collect();
        self.ui.canvas.clip(part.view.into(), [0.0; 4]);
        for (at, (line, state)) in part.lines.iter().zip(&states).enumerate() {
            // The ground of a chosen row has an edge of its own.
            let is_calm = |at: usize| states.get(at).is_none_or(|next| !next.is_selected);
            if is_calm(at) && is_calm(at + 1) && line.index + 1 < part.total {
                let y = (line.rect.bottom() - 1) as f32;
                let x = line.title.x;
                self.ui.feed_line(x as f32, y, (line.rect.right() - x) as f32);
            }
            match line.known.and_then(|known| rows.get(known)) {
                Some(row) => self.feed_row(line, part.icon_step, row, *state),
                None => self.missing_row(part, line, *state),
            }
            if state.is_selected && is_focused && theme.is_classic() {
                self.ui.focus(line.rect.inset(-3).into(), 0.0);
            }
        }
        self.ui.canvas.unclip();
        if let Some(scroll) = &part.scroll {
            self.scrollbar(scroll);
        }
    }

    fn feed_row(&mut self, line: &FeedLine, icon_step: i32, row: &FeedRow, state: RowState) {
        let theme = self.ui.theme;
        let RowState { is_selected, spot } = state;
        let ink = self.ui.row(line.rect.into(), false, is_selected, spot.is_some());
        let quiet = self.ui.feed_quiet(ink, is_selected, spot.is_some());
        let check = line.check(theme).into();
        if row.marked || spot.is_some() {
            self.ui.feed_check(check, row.marked, spot == Some(FeedSpot::Sign));
        } else if row.strong {
            self.ui.feed_dot(check, if is_selected { ink } else { theme.accent });
        }
        let font = theme.feed_font(row.strong);
        self.ui.canvas.label_cut(line.title.into(), &one_line(&row.title), font, ink, 0.0);
        self.words(line.words, row, ink, quiet);
        for (icon, at) in row.icons.iter().zip(0..) {
            let x = line.icons.x + at * icon_step;
            let y = line.icons.y + centered(line.icons.h, theme.feed_icon() as i32);
            self.ui.feed_icon(sign(*icon), x as f32, y as f32, quiet);
        }
        let note_ink = if row.strong { ink } else { quiet };
        self.ui.canvas.label_cut(
            line.note.into(),
            &one_line(&row.note),
            theme.small,
            note_ink,
            1.0,
        );
        if let Some(hint) = line.hint {
            self.ui.feed_hint(hint.into(), &row.hint, spot == Some(FeedSpot::Hint));
        }
        if let Some(key) = line.key {
            self.ui.key(key.into(), tr("key|Tab"));
        }
    }

    /// What the row is about, and after it as much of the text as there is room for.
    fn words(
        &mut self,
        room: Rect,
        row: &FeedRow,
        ink: os_look::skin::Rgba,
        quiet: os_look::skin::Rgba,
    ) {
        let theme = self.ui.theme;
        let (line, start) = (one_line(&row.line), one_line(&row.start));
        let font = theme.feed_font(row.strong);
        self.ui.canvas.label_cut(room.into(), &line, font, ink, 0.0);
        let used = if line.is_empty() { 0 } else { text_width(font, &line) + BETWEEN };
        let rest = Rect::new(room.x + used, room.y, room.w - used, room.h);
        if rest.w >= LEAST_START {
            self.ui.canvas.label_cut(rest.into(), &start, theme.feed_font(false), quiet, 0.0);
        }
    }

    /// Bars where the texts will be.
    fn missing_row(&mut self, part: &FeedPart, line: &FeedLine, state: RowState) {
        self.ui.row(line.rect.into(), false, state.is_selected, state.spot.is_some());
        // Texts have different lengths. The same row always gets the same ones.
        let share = |least: usize, step: usize| (least + line.index * step % 40) as i32;
        let title = Rect { w: line.title.w.min(260) * share(45, 17) / 100, ..line.title };
        let words = Rect { w: line.words.w.min(560) * share(55, 23) / 100, ..line.words };
        let note = Rect { x: line.rect.right() - 12 - 36, w: 36, ..line.title };
        let bars = if part.is_wide { [title, words, note] } else { [title, note, words] };
        for bar in bars {
            let y = bar.y + centered(bar.h, BAR_H);
            self.ui.feed_bar(Rect::new(bar.x, y, bar.w, BAR_H).into());
        }
    }
}

/// Without line breaks, which other people can write into these texts.
fn one_line(text: &str) -> Cow<'_, str> {
    let end = text.char_indices().nth(MOST_LETTERS).map_or(text.len(), |(at, _)| at);
    let text = &text[..end];
    if text.contains(char::is_control) {
        text.split(char::is_control)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .into()
    } else {
        text.into()
    }
}

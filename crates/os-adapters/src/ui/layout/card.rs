//! A card in the agent box: a question with its details and its answers.

use os_core::{TextStyle, UiNode};
use os_look::Theme;

use super::Surface;
use super::agent_box::{GAP, INDENT, Row, Rows};
use super::diff::DiffPart;
use super::permission::answers;
use super::size::{Size, line_height, natural_size, text_lines};
use super::text_area::{Lettering, editor_text_width};
use crate::ui::card::Card;
use crate::ui::rect::{Rect, centered, px};

/// The ids of what can scroll, on the window `desktop`.
pub const CARD_DETAIL: &str = "box.detail";
pub const CARD_DIFF: &str = "box.diff";

/// Between the content and the edges.
const PAD: i32 = 12;
const SENTENCE_GAP: i32 = 6;
/// What is longer scrolls, so that the answers and the input are always there.
const MAX_DETAIL_LINES: i32 = 5;
const MAX_DIFF_H: i32 = 170;

pub(super) fn card_rows(rows: &mut Rows, card: &Card, inner: i32, theme: &Theme) {
    let top = rows.y;
    let left = PAD + INDENT;
    let room = inner - left - PAD;
    let mut y = top + PAD;
    let sign = Rect::new(PAD, y + centered(line_height(theme, TextStyle::Strong), 16), 16, 16);
    let mut parts: Vec<(UiNode, Rect)> = Vec::new();

    let mut title_w = room;
    if let Some(stop) = &card.stop {
        let Size { w, h } = natural_size(stop, room, theme);
        title_w -= w + GAP;
        let top = sign.y + centered(sign.h, h);
        parts.push((stop.clone(), Rect::new(inner - PAD - w, top, w, h)));
    }
    let title = (&card.title, TextStyle::Strong, title_w);
    let sentences = card.sentences.iter().map(|(text, style)| (text, *style, room));
    let mut before = None;
    for (text, style, room) in std::iter::once(title).chain(sentences) {
        if before.replace(style) == Some(TextStyle::Normal) && style == TextStyle::Normal {
            y += SENTENCE_GAP;
        }
        let lines = text_lines(theme, text, style, room).len() as i32;
        let h = lines * line_height(theme, style);
        parts.push((UiNode::text(text, style), Rect::new(left, y, room, h)));
        y += h;
    }
    y += GAP;
    if !card.detail.is_empty() {
        let text_w = editor_text_width(room, theme);
        let lines = text_lines(theme, &card.detail, TextStyle::Normal, text_w).len() as i32;
        let shown = lines.clamp(1, MAX_DETAIL_LINES);
        let mut detail = UiNode::input(CARD_DETAIL, &card.detail, "");
        if let UiNode::Input { rows, .. } = &mut detail {
            // One line would be cut at its end, and not go on in the next one.
            *rows = shown.max(2) as u16;
        }
        let h = Lettering::in_box(theme, TextStyle::Normal).height(shown);
        parts.push((detail, Rect::new(left, y, room, h)));
        y += h + GAP;
    }
    if !card.diff.is_empty() {
        // A border and the bar are around the lines.
        let lines_w = room - 4 - px(theme.scroll_w);
        let h = (DiffPart::new(&card.diff, lines_w, theme).height() + 4).min(MAX_DIFF_H);
        let diff = UiNode::Diff { lines: card.diff.clone() };
        let scroll = UiNode::Scroll { id: CARD_DIFF.into(), follow: false, children: vec![diff] };
        parts.push((scroll, Rect::new(left, y, room, h)));
        y += h + GAP;
    }
    if !card.answers.is_empty() {
        y = answers(&mut parts, card.answers.clone(), Rect::new(left, y, room, 0), theme);
        y += PAD;
    }

    rows.part.card = Some((Rect::new(0, top, inner, y - top), sign, card.sign));
    let surface = Surface::Card;
    rows.widgets.extend(parts.into_iter().map(|(node, rect)| Row {
        node,
        rect,
        clip: None,
        surface,
    }));
    rows.y = y + PAD;
}

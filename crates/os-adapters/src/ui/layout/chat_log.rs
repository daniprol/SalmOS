//! A conversation: the time, who, and what they say next to it, so that all words start at the same
//! place.
//!
//! All of it is also one text, so that a selection can go over several lines.

use std::ops::Range;

use os_core::ui::{ChatKind, ChatLine, MarkLook};
use os_core::{TextStyle, UiNode};
use os_look::Theme;

use super::Parts;
use super::flush::text_margin;
use super::place::{Inside, Placer};
use super::scroll::ScrollArea;
use super::size::{line_height, text_font};
use crate::ui::font::{Font, closest_letter, text_length, text_width, wrap};
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::WidgetKey;

/// Between the time, the names and the words.
pub const GAP: i32 = 10;
/// Between what one person says and the next.
const BETWEEN: i32 = 3;
/// Above and below everything.
const EDGE: i32 = 8;
/// Longer names are cut, so that the words have room.
const MOST_FOR_NAMES: f32 = 128.0;
const LEAST_FOR_NAMES: f32 = 48.0;

#[derive(Debug, Clone, PartialEq)]
pub struct ChatPart {
    /// All lines as they are copied, such as `14:02 <ana> hello`.
    pub text: String,
    pub rows: Vec<ChatRow>,
    pub view: Rect,
    pub line_h: i32,
    pub font: Font,
    /// Where the times, the names and the words start. Names end `GAP` before the words.
    pub time_x: i32,
    pub names_x: i32,
    pub words_x: i32,
    /// The selected bytes of `text`. Empty when nothing is selected.
    pub selection: Range<usize>,
    pub scroll: Option<ScrollArea>,
}

/// One row on the screen. Long lines have several.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatRow {
    /// The number of the line that it is a part of.
    pub line: usize,
    pub y: i32,
    /// The bytes of the time and the name. Empty in all rows but the first one of a line.
    pub head: Range<usize>,
    /// The bytes of the words.
    pub words: Range<usize>,
    /// The parts of `words` that look different.
    pub marks: Vec<(Range<usize>, MarkLook)>,
}

/// What a click in a conversation can be on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatTarget {
    Who(String),
    Link(String),
}

impl ChatPart {
    /// The rows that show at least partly.
    pub fn shown_rows(&self) -> impl Iterator<Item = &ChatRow> {
        let first = self.rows.partition_point(|row| row.y + self.line_h <= self.view.y);
        self.rows[first..].iter().take_while(|row| row.y < self.view.bottom())
    }

    pub fn x_of(&self, row: &ChatRow, at: usize) -> f32 {
        let before = self.text.get(row.words.start..at).unwrap_or_default();
        self.words_x as f32 + text_length(self.font, before)
    }

    fn row_at(&self, y: i32) -> Option<&ChatRow> {
        let below = self.rows.partition_point(|row| row.y <= y);
        self.rows.get(below.saturating_sub(1))
    }

    /// The place in the text that is closest to a point. Beside the words it is the start of the
    /// line, so that a selection from there takes the time and the name too.
    pub fn position_at(&self, x: i32, y: i32) -> usize {
        let Some(row) = self.row_at(y) else { return 0 };
        if x < self.words_x - GAP && !row.head.is_empty() {
            return row.head.start;
        }
        let words = &self.text[row.words.clone()];
        row.words.start + closest_letter(self.font, words, (x - self.words_x) as f32)
    }

    /// The word at a place: everything between two spaces.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let Some((before, after)) = self.text.split_at_checked(at) else { return 0..0 };
        let start = before.trim_end_matches(|ch: char| !ch.is_whitespace()).len();
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        start..at + end
    }

    /// The name or the address under the mouse.
    pub fn target_at(&self, lines: &[ChatLine], x: i32, y: i32) -> Option<ChatTarget> {
        let row = self.row_at(y).filter(|row| y < row.y + self.line_h)?;
        let line = lines.get(row.line)?;
        if (self.names_x..self.words_x).contains(&x) && !row.head.is_empty() {
            return (!line.who.is_empty()).then(|| ChatTarget::Who(line.who.clone()));
        }
        let is_on = |range: &Range<usize>| {
            let (left, right) = (self.x_of(row, range.start), self.x_of(row, range.end));
            (left..right).contains(&(x as f32))
        };
        let (range, _) =
            row.marks.iter().find(|(range, look)| *look == MarkLook::Link && is_on(range))?;
        // An address can go on in the next row.
        let first = self.rows.iter().find(|other| other.line == row.line)?.words.start;
        let letter = self.text[first..range.start].chars().count();
        let mark = line.marks.iter().find(|mark| (mark.from..mark.to).contains(&letter))?;
        let address = line.text.chars().skip(mark.from).take(mark.to - mark.from);
        Some(ChatTarget::Link(address.collect()))
    }
}

impl<'a> Placer<'a, '_> {
    pub fn place_chat_log(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let UiNode::ChatLog { id, lines } = node else { return };
        let theme = self.theme;
        let bar = ScrollArea::bar_at_edge(rect, 0, theme);
        let mut part = write(lines, rect, bar, theme);
        let content_h = part.rows.last().map_or(0, |row| row.y + part.line_h) + EDGE;
        let offset = self.scroll_start(inside.window, id, true);
        let area = ScrollArea::new(rect, bar, content_h, rect.h, offset, theme);
        // A short conversation is at the bottom, next to where the person writes.
        let top = if area.max > 0 { -area.offset } else { (rect.h - content_h).max(0) };
        part.rows.iter_mut().for_each(|row| row.y += rect.y + top);
        part.scroll = (area.max > 0).then_some(area);
        let key = WidgetKey::new(inside.window, id);
        if let Some(selected) = self.view.selected.as_ref().filter(|it| it.key == key) {
            let [from, to] = [selected.from, selected.to].map(|at| boundary(&part.text, at));
            part.selection = from.min(to)..from.max(to);
        }
        self.add(node, rect, inside, Parts::ChatLog(part));
    }
}

/// Cuts the lines into rows. Their `y` counts from the start of the conversation.
fn write(lines: &[ChatLine], rect: Rect, bar: Rect, theme: &Theme) -> ChatPart {
    let font = text_font(theme, TextStyle::Normal);
    let line_h = line_height(theme, TextStyle::Normal);
    let margin = text_margin(theme);
    let time_x = rect.x + margin;
    let time_w = lines.iter().map(|line| text_width(theme.small, &line.time)).max().unwrap_or(0);
    let names_x = time_x + time_w + if time_w > 0 { GAP } else { 0 };
    let widest = lines.iter().map(|line| text_width(theme.strong, &line.who)).max().unwrap_or(0);
    let most = px(theme.text_size(MOST_FOR_NAMES)).min(rect.w / 4);
    let least = px(theme.text_size(LEAST_FOR_NAMES)).min(most);
    let names_w = if widest > 0 { widest.clamp(least, most) + GAP } else { 0 };
    let words_x = names_x + names_w;
    let words_w = (bar.x - 4 - words_x).max(px(text_length(font, "mmmm")));

    let mut part = ChatPart {
        text: String::new(),
        rows: Vec::new(),
        view: rect,
        line_h,
        font,
        time_x,
        names_x,
        words_x,
        selection: 0..0,
        scroll: None,
    };
    let mut y = EDGE;
    for (number, line) in lines.iter().enumerate() {
        let head_start = part.text.len();
        part.text.push_str(&head(line));
        let start = part.text.len();
        part.text.push_str(&line.text);
        let byte_of = |letter: usize| {
            let at = line.text.char_indices().nth(letter).map_or(line.text.len(), |(at, _)| at);
            start + at
        };
        let marks: Vec<_> =
            line.marks.iter().map(|it| (byte_of(it.from)..byte_of(it.to), it.look)).collect();
        for (index, row) in wrap(font, &line.text, words_w).into_iter().enumerate() {
            let words = start + row.start..start + row.end;
            let here = |(range, look): &(Range<usize>, MarkLook)| {
                let shown = range.start.max(words.start)..range.end.min(words.end);
                (!shown.is_empty()).then_some((shown, *look))
            };
            let marks = marks.iter().filter_map(here).collect();
            let head = if index == 0 { head_start..start } else { start..start };
            part.rows.push(ChatRow { line: number, y, head, words, marks });
            y += line_h;
        }
        y += BETWEEN;
        part.text.push('\n');
    }
    part
}

/// What a copied line starts with.
fn head(line: &ChatLine) -> String {
    let time = if line.time.is_empty() { String::new() } else { format!("{} ", line.time) };
    let who = &line.who;
    match line.kind {
        _ if who.is_empty() => time,
        ChatKind::Did => format!("{time}* {who} "),
        ChatKind::Notice => format!("{time}-{who}- "),
        _ => format!("{time}<{who}> "),
    }
}

/// The closest place that is not in the middle of a letter.
fn boundary(text: &str, at: usize) -> usize {
    (0..=at.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0)
}

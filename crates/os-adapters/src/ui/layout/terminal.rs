//! A terminal: the output and the line that is being typed, in letters of the same width.
//!
//! All rows are parts of one text, so that a selection can go from the output into the line.

use std::borrow::Cow;
use std::ops::Range;

use os_core::{ButtonKind, TextStyle, Theme, UiNode};

use super::place::{Inside, Placer};
use super::scroll::ScrollArea;
use super::size::{line_height, natural_size, text_look};
use super::terminal_rows::{TerminalRow, Text};
use super::{Parts, Placed};
use crate::ui::font::{Face, advance, text_length};
use crate::ui::rect::{FineRect, Rect};
use crate::ui::themes::is_smooth;
use crate::ui::view_state::{FIX, SCROLL_END, ViewState, WidgetKey};

/// The space between the edge and the letters.
const PAD: i32 = 8;
const CARET_H: i32 = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct TerminalPart {
    /// Everything that can be selected: the lines, the prompt, and what is typed.
    pub text: String,
    pub rows: Vec<TerminalRow>,
    /// The indexes of the rows that show. A row shows as a whole or not at all.
    pub shown: Range<usize>,
    pub face: Face,
    /// The top left corner of the first row that shows.
    pub x: i32,
    pub y: i32,
    pub line_h: i32,
    /// Where in `text` the typed part starts.
    pub typed_at: usize,
    /// The letter under the caret. `None` when its row doesn't show.
    pub caret: Option<FineRect>,
    /// The selected bytes of `text`. Empty when nothing is selected.
    pub selection: Range<usize>,
    pub scroll: Option<ScrollArea>,
    /// It goes up to the edges of its window. Otherwise it is a sunken box among other widgets.
    pub fills_window: bool,
}

impl TerminalPart {
    /// The rows that show, with the height where their letters start.
    pub fn shown_rows(&self) -> impl Iterator<Item = (&TerminalRow, i32)> {
        let ys = (0..).map(|row| self.y + row * self.line_h);
        self.rows[self.shown.clone()].iter().zip(ys)
    }

    /// Where a letter of a row starts.
    pub fn x_of(&self, row: &TerminalRow, at: usize) -> f32 {
        let before = self.text.get(row.range.start..at).unwrap_or_default();
        self.x as f32 + text_length(self.face, before)
    }

    /// The place in the text that is closest to a point.
    pub fn position_at(&self, x: i32, y: i32) -> usize {
        let last = self.shown.len() as i32 - 1;
        let row = (y - self.y + 2).div_euclid(self.line_h).clamp(0, last.max(0)) as usize;
        let Some(row) = self.rows.get(self.shown.start + row) else { return 0 };
        let mut letter_x = self.x as f32;
        for (at, ch) in self.text[row.range.clone()].char_indices() {
            let letter_w = advance(self.face, ch);
            if (x as f32) < letter_x + letter_w / 2.0 {
                return row.range.start + at;
            }
            letter_x += letter_w;
        }
        row.range.end
    }

    /// The word at a place: everything between two spaces, such as a path.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let Some((before, after)) = self.text.split_at_checked(at) else { return 0..0 };
        let start = before.trim_end_matches(|ch: char| !ch.is_whitespace()).len();
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        start..at + end
    }
}

impl<'a> Placer<'a, '_> {
    /// Places the terminal and, behind its last output, the Fix button.
    pub fn place_terminal(&mut self, node: &'a UiNode, rect: Rect, inside: Inside<'a>) {
        let theme = self.theme;
        let UiNode::Terminal { id, fix, .. } = node else { return };
        let key = WidgetKey::new(inside.window, id);
        let button = UiNode::button(FIX, "Fix", ButtonKind::Fix);
        let size = natural_size(&button, rect.w, theme);
        let fix_w = fix.then_some(size.w);
        let fills_window = rect.x <= inside.clip.x && rect.right() >= inside.clip.right();
        let bar = if fills_window {
            bar_of_window(rect, theme)
        } else {
            ScrollArea::bar_at_edge(rect, 2, theme)
        };
        let (mut part, corner) = terminal(node, &key, (rect, bar), fix_w, self.view, theme);
        part.fills_window = fills_window;
        self.add(node, rect, inside, Parts::Terminal(part));
        let Some((x, y)) = corner else { return };
        self.placed.push(Placed {
            node: Cow::Owned(button),
            rect: Rect::new(x, y - 3, size.w, size.h),
            clip: rect.intersect(inside.clip),
            window: inside.window,
            surface: inside.surface,
            parts: Parts::None,
        });
    }
}

/// The parts of a terminal, and the corner of the text on its Fix button, if that shows.
fn terminal(
    node: &UiNode,
    key: &WidgetKey,
    (rect, bar): (Rect, Rect),
    fix_w: Option<i32>,
    view: &ViewState,
    theme: &Theme,
) -> (TerminalPart, Option<(i32, i32)>) {
    let (lines, prompt, value, busy) = match node {
        UiNode::Terminal { lines, prompt, value, busy, .. } => {
            (lines.as_slice(), prompt.as_str(), value.as_str(), *busy)
        }
        _ => (&[][..], "", "", false),
    };
    let (face, _) = text_look(theme, TextStyle::Mono);
    let smooth = is_smooth(theme);
    let line_h = line_height(theme) + i32::from(smooth);
    let visible = ((rect.h - PAD * 2 + line_h - CARET_H) / line_h).max(1) as usize;

    let mut text = Text::new(face, rect.w - PAD * 2, fix_w);
    text.write_all(lines, prompt, value, busy);
    if text.rows.len() > visible {
        let right = PAD.max(rect.right() - bar.x + if smooth { 0 } else { 4 });
        text = Text::new(face, rect.w - PAD - right, fix_w);
        text.write_all(lines, prompt, value, busy);
    }
    let Text { text, rows, typed_at, fix, .. } = text;

    let is_focused = view.focus.as_ref() == Some(key);
    let byte_at = |position: usize| {
        let place = value.char_indices().nth(position).map_or(value.len(), |(at, _)| at);
        typed_at + place
    };
    let caret_at = byte_at(if is_focused { view.caret.position } else { usize::MAX });
    let anchor = if is_focused { byte_at(view.caret.anchor) } else { caret_at };
    let caret_row = rows.iter().rposition(|row| row.range.start <= caret_at).unwrap_or(0);

    let last = rows.len().saturating_sub(visible);
    let mut offset = view.scroll.get(key).copied().unwrap_or(SCROLL_END);
    if is_focused && !view.caret.scrolled_away {
        offset = offset.min(caret_row as i32 * line_h);
    }
    let (content_h, visible_h) = (rows.len() as i32 * line_h, visible as i32 * line_h);
    let scroll =
        (last > 0).then(|| ScrollArea::new(rect, bar, content_h, visible_h, offset, theme));
    let offset = scroll.as_ref().map_or(0, |area| area.offset);
    let first = ((offset + line_h / 2) / line_h) as usize;
    let mut part = TerminalPart {
        shown: first..(first + visible).min(rows.len()),
        text,
        rows,
        face,
        x: rect.x + PAD,
        y: rect.y + PAD,
        line_h,
        typed_at,
        caret: None,
        selection: caret_at.min(anchor)..caret_at.max(anchor),
        scroll,
        fills_window: false,
    };
    if part.selection.is_empty()
        && let Some(selected) = view.selected.as_ref().filter(|selected| selected.key == *key)
    {
        let [from, to] = [selected.from, selected.to].map(|at| boundary(&part.text, at));
        part.selection = from.min(to)..from.max(to);
    }
    let y_of = |row: usize| part.y + (row - part.shown.start) as i32 * line_h;
    if part.shown.contains(&caret_row) {
        part.caret = Some(FineRect {
            x: part.x_of(&part.rows[caret_row], caret_at),
            y: (y_of(caret_row) - 1) as f32,
            w: advance(face, ' '),
            h: CARET_H as f32,
        });
    }
    let fix = fix.filter(|(row, _)| part.shown.contains(row));
    let corner = fix.map(|(row, x)| (part.x + x, y_of(row)));
    (part, corner)
}

/// Smooth themes have a thin bar in the empty space at the edge, above the round corner. The
/// others have a wide one from top to bottom.
fn bar_of_window(rect: Rect, theme: &Theme) -> Rect {
    let w = i32::from(theme.scrollbar.w);
    let (above, below) = if is_smooth(theme) { (2, 6) } else { (0, 0) };
    Rect::new(rect.right() - w, rect.y + above, w, rect.h - above - below)
}

/// The closest place that is not in the middle of a letter.
fn boundary(text: &str, at: usize) -> usize {
    (0..=at.min(text.len())).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0)
}

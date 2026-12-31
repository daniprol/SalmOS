//! Marks in texts: the letters that are new, and the place where some are gone.

use std::ops::Range;

use os_core::{AgentMark, MarkKind};
use os_look::text::{Font, shorten};

use super::{AROUND, Found, MarkShape};
use crate::ui::font::text_width;
use crate::ui::layout::{DocumentPart, DocumentRow, TextArea};
use crate::ui::rect::Rect;

/// Before the text that is gone, and the least room for it.
const BEFORE_OLD: i32 = 6;
const LEAST_OLD_W: i32 = 44;

impl Found {
    /// `x` says how wide the letters between two places of the same line are.
    pub fn in_letters(
        mark: &AgentMark,
        rows: impl Iterator<Item = (Range<usize>, Rect)>,
        bytes: Range<usize>,
        x: impl Fn(usize, usize) -> i32,
        clip: Rect,
        font: Font,
    ) -> Found {
        if !bytes.is_empty() {
            let areas = rows.filter_map(|(line, place)| {
                let (from, to) = (bytes.start.max(line.start), bytes.end.min(line.end));
                let left = place.x + (from < to).then(|| x(line.start, from))? - 1;
                Some(Rect::new(left, place.y, x(from, to) + 2, place.h))
            });
            let areas = areas.collect();
            return Found { shape: MarkShape::Letters, areas, clip, old: None };
        }
        let at = bytes.start;
        let row = rows.filter(|(line, _)| line.start <= at).last();
        let Some((line, place)) = row else {
            return Found { shape: MarkShape::Gap, areas: Vec::new(), clip, old: None };
        };
        let left = place.x + x(line.start, at.min(line.end));
        let old = (at >= line.end)
            .then(|| old_beside(mark, Rect { x: left, ..place }, clip, font))
            .flatten();
        let areas = vec![Rect::new(left, place.y, 2, place.h)];
        Found { shape: MarkShape::Gap, areas, clip, old }
    }
}

/// The text that is gone, after the end of the line that begins at `end`.
fn old_beside(mark: &AgentMark, end: Rect, clip: Rect, font: Font) -> Option<(Rect, String)> {
    let MarkKind::Gone { old } = &mark.kind else { return None };
    let x = end.x + BEFORE_OLD;
    let room = clip.right() - x - BEFORE_OLD;
    let words = old.split_whitespace().collect::<Vec<_>>().join(" ");
    let is_there = end.y >= clip.y && end.bottom() <= clip.bottom();
    if room < LEAST_OLD_W || !is_there || words.is_empty() {
        return None;
    }
    let words = shorten(&words, font, (room - AROUND * 4) as f32).into_owned();
    let w = text_width(font, &words) + AROUND * 4;
    Some((Rect { x, w, ..end }, words))
}

pub fn in_document(
    mark: &AgentMark,
    document: &DocumentPart,
    (line, count): (usize, usize),
    part: Option<(usize, usize)>,
    clip: Rect,
) -> Option<Found> {
    let row_place = |row: &DocumentRow| {
        let words = row.words();
        let w = row
            .letters
            .as_ref()
            .map_or(0.0, |letters| letters.x_at(row.range.end) - letters.x_at(row.range.start));
        Rect { w: w.ceil() as i32, ..words }
    };
    if count == 0 {
        let before = line.checked_sub(1);
        let above = document.rows.iter().rev().find(|row| Some(row.line) == before && row.is_last);
        let Some(row) = above else {
            let next = document.rows.iter().find(|row| row.line == line)?.words();
            return Some(Found::line(Rect { y: next.y - 1, h: 2, ..next }, clip));
        };
        let place = row_place(row);
        let old = old_beside(mark, Rect { x: place.right(), ..place }, clip, row.font);
        let line = Rect { y: place.bottom(), h: 2, ..row.rect };
        return Some(Found { old, ..Found::line(line, clip) });
    }
    if let Some(part) = part {
        let rows: Vec<_> = document.rows.iter().filter(|row| row.line == line).collect();
        let first = rows.first()?;
        let letters = first.letters.clone()?;
        let bytes = letters.byte_of(part.0)..letters.byte_of(part.1);
        let places = rows.iter().map(|row| (row.range.clone(), row.words()));
        let x = |from: usize, to: usize| (letters.x_at(to) - letters.x_at(from)).round() as i32;
        return Some(Found::in_letters(mark, places, bytes, x, clip, first.font));
    }
    let shown = document.rows.iter().filter(|row| (line..line + count).contains(&row.line));
    let areas = shown.map(row_place).filter(|it| it.w > 0);
    // Several lines are one area.
    let area =
        areas.reduce(Rect::union).map(|it| Rect { x: it.x - AROUND, w: it.w + AROUND * 2, ..it });
    Some(Found::area(area.into_iter().collect(), clip))
}

pub fn in_input(
    mark: &AgentMark,
    area: &TextArea,
    rows: Option<(usize, usize)>,
    part: Option<(usize, usize)>,
    clip: Rect,
) -> Found {
    let text = &*area.text;
    // Where each line begins that somebody ended with Enter.
    let starts: Vec<usize> =
        [0].into_iter().chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
    let start = |line: usize| starts.get(line).copied().unwrap_or(text.len());
    let end = |line: usize| starts.get(line + 1).map_or(text.len(), |next| next - 1);
    let places =
        || area.lines.iter().enumerate().map(|(row, it)| (it.clone(), area.line_rect(row)));
    let x = |from: usize, to: usize| area.length(&text[from..to]);
    let line = rows.map_or(0, |(line, _)| line);
    if rows.is_some_and(|(_, count)| count == 0) {
        // The end of the line before it.
        let at = line.checked_sub(1).map_or(0, end);
        return Found::in_letters(mark, places(), at..at, x, clip, area.font);
    }
    let bytes = match part {
        Some(part) => {
            let part = bytes_of(&text[start(line)..end(line)], part);
            start(line) + part.start..start(line) + part.end
        }
        None => start(line)..end(line + rows.map_or(1, |(_, count)| count) - 1),
    };
    Found::in_letters(mark, places(), bytes, x, clip, area.font)
}

/// Letters as bytes.
pub fn bytes_of(text: &str, (from, to): (usize, usize)) -> Range<usize> {
    let byte = |letter| text.char_indices().nth(letter).map_or(text.len(), |(at, _)| at);
    byte(from)..byte(to)
}

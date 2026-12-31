//! Where the marks on what an agent did are on the screen: around rows, cells and widgets, behind letters, and as a
//! small sign where something is gone. They are over the finished window and move nothing in it.

mod in_text;

use std::ptr;

use os_core::{AgentMark, Desktop, MarkKind, UiNode};
use os_look::Theme;

use super::document::CELL_MARGIN;
use super::size::{line_height, text_font};
use super::{DocumentPart, Parts, Placed, RowsPart, Sheet};
use crate::ui::font::text_width;
use crate::ui::rect::Rect;
use in_text::{bytes_of, in_document, in_input};

/// Around letters, so that the ground doesn't touch them.
const AROUND: i32 = 2;
/// How far from the sign for something that is gone a click still counts.
const NEAR: i32 = 4;

/// One mark and its place on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkBox<'a> {
    pub window: &'a str,
    pub mark: &'a AgentMark,
    pub shape: MarkShape,
    /// Without what is scrolled out of view. A text can go on in the next line.
    pub areas: Vec<Rect>,
    /// What was there before it was gone, where there is room beside the text.
    pub old: Option<(Rect, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkShape {
    /// Rows, cells or a whole widget.
    Area,
    Letters,
    /// Between two letters.
    Gap,
    /// Between two rows.
    Line,
}

impl MarkBox<'_> {
    pub fn has(&self, x: i32, y: i32) -> bool {
        let near = match self.shape {
            MarkShape::Area | MarkShape::Letters => 0,
            MarkShape::Gap | MarkShape::Line => NEAR,
        };
        let old = self.old.iter().map(|(place, _)| place);
        self.areas.iter().map(|it| it.inset(-near)).chain(old.copied()).any(|it| it.contains(x, y))
    }

    /// There is more to say than that it is new.
    pub fn says_something(&self) -> bool {
        self.mark.kind != MarkKind::New || self.mark.doubt.is_some() || self.mark.source.is_some()
    }
}

/// The marks of a window that can be seen now. Those with a doubt come last, so they are on top.
pub fn marks_of<'a>(boxes: &[Placed<'a>], desktop: &'a Desktop, theme: &Theme) -> Vec<MarkBox<'a>> {
    let Some((frame, content)) = boxes.split_first() else { return Vec::new() };
    let Some(marks) = desktop.marks.get(frame.window) else { return Vec::new() };
    let all = marks.marks.iter().filter_map(|mark| {
        let (placed, node) = placed_at(frame, content, &mark.place.path)?;
        let found = Found::new(mark, node, &placed, theme)?;
        let areas = found.areas.into_iter().map(|area| area.intersect(found.clip));
        let areas: Vec<Rect> = areas.filter(|area| area.w > 0 && area.h > 0).collect();
        let old = found.old.filter(|_| !areas.is_empty());
        let shape = found.shape;
        (!areas.is_empty()).then_some(MarkBox { window: frame.window, mark, shape, areas, old })
    });
    let mut all: Vec<MarkBox> = all.collect();
    all.sort_by_key(|it| it.mark.doubt.is_some());
    all
}

/// Rows below each other that only are new have one edge around all of them.
pub fn joined<'l>(marks: impl Iterator<Item = &'l MarkBox<'l>>) -> Vec<(&'l MarkBox<'l>, Rect)> {
    let mut all: Vec<(&MarkBox, Rect)> = Vec::new();
    for mark in marks {
        for area in &mark.areas {
            let is_quiet = |it: &MarkBox| {
                it.shape == MarkShape::Area
                    && it.mark.kind == MarkKind::New
                    && it.mark.doubt.is_none()
            };
            match all.last_mut() {
                Some((last, above))
                    if is_quiet(last)
                        && is_quiet(mark)
                        && last.mark.place.path == mark.mark.place.path
                        && (above.x, above.bottom()) == (area.x, area.y) =>
                {
                    *above = above.union(*area);
                }
                _ => all.push((mark, *area)),
            }
        }
    }
    all
}

/// The widget at the end of a way, and the boxes of it or of what is in it.
pub fn placed_at<'l, 'a>(
    frame: &'l Placed<'a>,
    content: &'l [Placed<'a>],
    path: &[usize],
) -> Option<(Vec<&'l Placed<'a>>, &'l UiNode)> {
    let mut node = &*frame.node;
    for index in path {
        node = node.children().get(*index).copied()?;
    }
    let mut inside = Vec::new();
    add_all(node, &mut inside);
    let is_inside = |placed: &&Placed| inside.iter().any(|it| ptr::eq(*it, &*placed.node));
    let placed: Vec<_> = content.iter().filter(is_inside).collect();
    (!placed.is_empty()).then_some((placed, node))
}

fn add_all<'n>(node: &'n UiNode, all: &mut Vec<&'n UiNode>) {
    all.push(node);
    node.children().into_iter().for_each(|child| add_all(child, all));
}

struct Found {
    shape: MarkShape,
    areas: Vec<Rect>,
    clip: Rect,
    old: Option<(Rect, String)>,
}

impl Found {
    fn new(mark: &AgentMark, node: &UiNode, placed: &[&Placed], theme: &Theme) -> Option<Found> {
        let first = placed.first()?;
        let (rows, part) = (mark.place.rows, mark.place.part);
        let within = |view: Rect| first.clip.intersect(view);
        match (node, &first.parts) {
            (_, Parts::Rows(list)) => Some(in_list(node, list, rows?, part, within(list.view))),
            (_, Parts::Document(document)) => {
                let clip = within(document.view);
                match &document.sheet {
                    Some(sheet) => Some(in_sheet(document, sheet, rows?, part, clip)),
                    None => in_document(mark, document, rows?, part, clip),
                }
            }
            (_, Parts::TextArea(area)) if rows.is_some() || part.is_some() => {
                Some(in_input(mark, area, rows, part, within(area.view)))
            }
            (UiNode::Text { content, style, .. }, Parts::Lines(lines)) if part.is_some() => {
                let font = text_font(theme, *style);
                let h = line_height(theme, *style);
                let place = |row: usize| Rect { y: first.rect.y + row as i32 * h, h, ..first.rect };
                let rows = lines.iter().enumerate().map(|(row, line)| (line.clone(), place(row)));
                let x = |from: usize, to: usize| text_width(font, &content[from..to]);
                let bytes = bytes_of(content, part?);
                Some(Found::in_letters(mark, rows, bytes, x, first.clip, theme.body))
            }
            _ => {
                let around = |rect: Rect| rect.inset(-AROUND);
                let whole = placed.iter().fold(first.rect, |all, it| all.union(it.rect));
                Some(match rows {
                    Some((after, 0)) => {
                        let y = if after > 0 { whole.bottom() } else { whole.y - 2 };
                        Found::line(Rect::new(whole.x, y, whole.w, 2), first.clip)
                    }
                    _ => Found::area(vec![around(whole)], first.clip),
                })
            }
        }
    }

    fn area(areas: Vec<Rect>, clip: Rect) -> Found {
        Found { shape: MarkShape::Area, areas, clip, old: None }
    }

    fn line(line: Rect, clip: Rect) -> Found {
        // Above the first row it would be outside.
        let y = line.y.min(clip.bottom() - line.h).max(clip.y);
        let is_near = (line.y - y).abs() <= NEAR;
        let areas = if is_near { vec![Rect { y, ..line }] } else { Vec::new() };
        Found { shape: MarkShape::Line, areas, clip, old: None }
    }
}

fn in_list(
    node: &UiNode,
    list: &RowsPart,
    (row, count): (usize, usize),
    part: Option<(usize, usize)>,
    clip: Rect,
) -> Found {
    let rows = |at: usize| list.rows.iter().find(|(index, _)| *index == at).map(|(_, row)| *row);
    if count == 0 {
        let above = rows(row).map(|place| Rect { h: 2, y: place.y - 1, ..place });
        let below = row.checked_sub(1).and_then(rows);
        let below = || below.map(|place| Rect { h: 2, y: place.bottom() - 1, ..place });
        return match above.or_else(below) {
            Some(line) => Found::line(line, clip),
            None => Found::area(Vec::new(), clip),
        };
    }
    let mut shown = list.rows.iter().filter(|(at, _)| (row..row + count).contains(at));
    let Some((_, first)) = shown.next() else { return Found::area(Vec::new(), clip) };
    let whole = shown.fold(*first, |all, (_, place)| all.union(*place));
    let has_cells =
        matches!(node, UiNode::Table { rows, .. } if rows.iter().any(|it| it.len() > 1));
    let place = part.filter(|_| has_cells).and_then(|part| {
        let (x, _) = *list.columns.get(part.0)?;
        let (last, w) = *list.columns.get(part.1.max(part.0 + 1) - 1)?;
        let left = (x - CELL_MARGIN).max(whole.x);
        Some(Rect { x: left, w: (last + w).min(whole.right()) - left, ..whole })
    });
    Found::area(vec![place.unwrap_or(whole)], clip)
}

fn in_sheet(
    document: &DocumentPart,
    sheet: &Sheet,
    (row, count): (usize, usize),
    part: Option<(usize, usize)>,
    clip: Rect,
) -> Found {
    let place = |at: usize| document.rows.iter().find(|it| it.line == at).map(|it| it.rect);
    if count == 0 {
        let above = place(row).map(|it| Rect { h: 2, y: it.y - 1, ..it });
        let below = row.checked_sub(1).and_then(place);
        let line = above.or(below.map(|it| Rect { h: 2, y: it.bottom() - 1, ..it }));
        return match line {
            Some(line) => Found::line(line, clip),
            None => Found::area(Vec::new(), clip),
        };
    }
    let shown = |line: usize| (row..row + count).contains(&line);
    let rows = document.rows.iter().zip(&sheet.cells).filter(|(it, _)| shown(it.line));
    let places = rows.map(|(it, cells)| {
        let cells = cells.as_deref().unwrap_or_default();
        let text_w = |at: usize| {
            let cell = cells.get(at)?;
            Some(text_width(it.font, &cell.text) + CELL_MARGIN * 2)
        };
        let (from, to) = part.unwrap_or((0, cells.len().max(1)));
        let last = to.max(from + 1) - 1;
        let start = sheet.columns.get(from).map_or(it.rect.x, |(x, _)| *x);
        let (x, w) = sheet.columns.get(last).copied().unwrap_or((it.rect.x, it.rect.w));
        // A long text goes on over the empty cells beside it.
        let is_free = cells.get(last + 1).is_none_or(|cell| cell.text.is_empty());
        let w = if is_free { w.max(text_w(last).unwrap_or(0)) } else { w };
        Rect { x: start, w: x + w - start, ..it.rect }
    });
    Found::area(places.reduce(Rect::union).into_iter().collect(), clip)
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod tests;

//! What the cells of a row look like. A row has its looks with it, so they go along when the row moves, and come back
//! when somebody takes a change back.

use std::ops::Range;

use serde::{Deserialize, Serialize};

/// Some cells of a [`Row`](super::LineKind::Row) that look different, or some columns in the title of a sheet. It
/// counts cells from 0, and `to` is the one after the last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellMark {
    pub from: usize,
    pub to: usize,
    pub look: CellLook,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellLook {
    /// How numbers are written, in the words of Excel, such as `0.00%`.
    Format(String),
    Bold,
    Italic,
    Underlined,
    Struck,
    /// The colors of the letters and of the ground, as `0xff8800`.
    Ink(u32),
    Ground(u32),
    Side(Side),
    /// The first of these cells takes the room of all, and of so many rows.
    Merged(usize),
    // Only in the title of a sheet.
    /// How wide each of these columns is, in letters.
    Width(u32),
    /// These columns, or the whole sheet when it is all of them.
    Hidden,
    /// These columns and so many rows stay in their place when somebody scrolls.
    Frozen(usize),
}

/// The side of its cell that a text is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Center,
    Right,
}

/// All looks of one cell together.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CellStyle {
    pub format: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub struck: bool,
    pub ink: Option<u32>,
    pub ground: Option<u32>,
    pub side: Option<Side>,
}

impl CellLook {
    /// Whether a cell can have only one of the two.
    fn is_instead_of(&self, other: &CellLook) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

impl CellMark {
    pub fn has(&self, column: usize) -> bool {
        (self.from..self.to).contains(&column)
    }
}

/// The looks of the cell in this column.
pub fn style_of(marks: &[CellMark], column: usize) -> CellStyle {
    let mut style = CellStyle::default();
    for mark in marks.iter().filter(|mark| mark.has(column)) {
        match &mark.look {
            CellLook::Format(format) => style.format = Some(format.clone()),
            CellLook::Bold => style.bold = true,
            CellLook::Italic => style.italic = true,
            CellLook::Underlined => style.underlined = true,
            CellLook::Struck => style.struck = true,
            CellLook::Ink(ink) => style.ink = Some(*ink),
            CellLook::Ground(ground) => style.ground = Some(*ground),
            CellLook::Side(side) => style.side = Some(*side),
            CellLook::Merged(_) | CellLook::Width(_) | CellLook::Hidden | CellLook::Frozen(_) => {}
        }
    }
    style
}

impl CellStyle {
    /// The looks that make this style.
    pub fn looks(&self) -> Vec<CellLook> {
        let flags = [
            (self.bold, CellLook::Bold),
            (self.italic, CellLook::Italic),
            (self.underlined, CellLook::Underlined),
            (self.struck, CellLook::Struck),
        ];
        let format = self.format.iter().cloned().map(CellLook::Format);
        let flags = flags.into_iter().filter(|(is_on, _)| *is_on).map(|(_, look)| look);
        let colors = [self.ink.map(CellLook::Ink), self.ground.map(CellLook::Ground)];
        let colors = colors.into_iter().flatten().chain(self.side.map(CellLook::Side));
        format.chain(flags).chain(colors).collect()
    }
}

/// Gives cells a look, or takes it away. A color or a format takes the place of another one.
pub fn set_look(marks: &mut Vec<CellMark>, cells: Range<usize>, look: &CellLook, is_on: bool) {
    let old = std::mem::take(marks);
    for mark in old {
        if !mark.look.is_instead_of(look) || mark.to <= cells.start || mark.from >= cells.end {
            marks.push(mark);
            continue;
        }
        if mark.from < cells.start {
            marks.push(CellMark { to: cells.start, ..mark.clone() });
        }
        if mark.to > cells.end {
            marks.push(CellMark { from: cells.end, ..mark });
        }
    }
    if is_on && !cells.is_empty() {
        marks.push(CellMark { from: cells.start, to: cells.end, look: look.clone() });
    }
    tidy(marks);
}

/// Puts the marks in their one order, with one mark for neighbors that look the same. So two rows that look the same
/// are the same.
pub fn tidy(marks: &mut Vec<CellMark>) {
    marks.sort_by(|a, b| a.look.cmp(&b.look).then(a.from.cmp(&b.from)));
    marks.dedup_by(|next, last| {
        let joins = next.look == last.look
            && next.from <= last.to
            && !matches!(last.look, CellLook::Merged(_));
        if joins {
            last.to = last.to.max(next.to);
        }
        joins
    });
}

/// Makes room for `count` cells before the cell `at`. They look like the one before them.
pub fn insert_cells(marks: &mut [CellMark], at: usize, count: usize) {
    for mark in marks {
        let goes_on = mark.to > at || (mark.to == at && !matches!(mark.look, CellLook::Merged(_)));
        if mark.from >= at {
            (mark.from, mark.to) = (mark.from + count, mark.to + count);
        } else if goes_on {
            mark.to += count;
        }
    }
}

/// Takes out the marks of some cells.
pub fn remove_cells(marks: &mut Vec<CellMark>, cells: Range<usize>) {
    let count = cells.len();
    let moved = |at: usize| if at >= cells.end { at - count } else { at.min(cells.start) };
    for mark in marks.iter_mut() {
        (mark.from, mark.to) = (moved(mark.from), moved(mark.to));
    }
    marks.retain(|mark| mark.from < mark.to);
    tidy(marks);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(from: usize, to: usize, look: CellLook) -> CellMark {
        CellMark { from, to, look }
    }

    #[test]
    fn a_color_takes_the_place_of_another_one() {
        let mut marks = Vec::new();
        set_look(&mut marks, 0..5, &CellLook::Ink(1), true);
        set_look(&mut marks, 1..3, &CellLook::Bold, true);
        set_look(&mut marks, 2..3, &CellLook::Ink(2), true);
        let ink = |from, to, ink| mark(from, to, CellLook::Ink(ink));
        let expected = [mark(1, 3, CellLook::Bold), ink(0, 2, 1), ink(3, 5, 1), ink(2, 3, 2)];
        assert_eq!(marks, expected);
        let style = style_of(&marks, 2);
        assert_eq!(style, CellStyle { bold: true, ink: Some(2), ..CellStyle::default() });
        assert_eq!(style.looks(), [CellLook::Bold, CellLook::Ink(2)]);
        set_look(&mut marks, 2..3, &CellLook::Ink(1), true);
        set_look(&mut marks, 0..9, &CellLook::Bold, false);
        assert_eq!(marks, [ink(0, 5, 1)]);
    }

    #[test]
    fn looks_go_along_with_their_cells() {
        let mut marks = vec![mark(1, 3, CellLook::Bold), mark(4, 5, CellLook::Ink(1))];
        insert_cells(&mut marks, 3, 2);
        assert_eq!(marks, [mark(1, 5, CellLook::Bold), mark(6, 7, CellLook::Ink(1))]);
        remove_cells(&mut marks, 3..5);
        assert_eq!(marks, [mark(1, 3, CellLook::Bold), mark(4, 5, CellLook::Ink(1))]);
        remove_cells(&mut marks, 0..4);
        assert_eq!(marks, [mark(0, 1, CellLook::Ink(1))]);
    }

    #[test]
    fn looks_are_short_in_json() {
        let looks = [CellLook::Bold, CellLook::Format("0%".into()), CellLook::Side(Side::Right)];
        let json = serde_json::to_string(&looks).unwrap();
        assert_eq!(json, r#"["bold",{"format":"0%"},{"side":"right"}]"#);
    }
}

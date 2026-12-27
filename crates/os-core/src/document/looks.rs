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
    /// The colors of the letters and of the ground, as `#ff8800`.
    #[serde(with = "color")]
    Ink(u32),
    #[serde(with = "color")]
    Ground(u32),
    Side(Side),
    /// The first of these cells takes the room of all, and of so many rows.
    Merged(usize),
    /// What people have written about one cell. It stays with this cell when the words in it go elsewhere.
    Comment(String),
    // Only in the title of a sheet.
    /// How wide each of these columns is, in letters.
    Width(u32),
    /// These columns, or the whole sheet when it is all of them.
    Hidden,
    /// These columns and so many rows stay in their place when somebody scrolls.
    Frozen(usize),
    /// The number that the first of these columns had in the file as it was opened. New columns have none.
    Origin(usize),
}

/// The number that a column had in the file as it was opened.
pub fn origin_of(marks: &[CellMark], column: usize) -> Option<usize> {
    marks.iter().filter(|mark| mark.has(column)).find_map(|mark| match mark.look {
        CellLook::Origin(first) => Some(first + column - mark.from),
        _ => None,
    })
}

/// What people have written about the cell in this column.
pub fn comment_on(marks: &[CellMark], column: usize) -> Option<&str> {
    marks.iter().filter(|mark| mark.has(column)).find_map(|mark| match &mark.look {
        CellLook::Comment(text) => Some(text.as_str()),
        _ => None,
    })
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
    /// Whether somebody can give it to any cell. The others are about columns and rows.
    pub fn is_style(&self) -> bool {
        !matches!(
            self,
            CellLook::Merged(_)
                | CellLook::Comment(_)
                | CellLook::Width(_)
                | CellLook::Hidden
                | CellLook::Frozen(_)
                | CellLook::Origin(_)
        )
    }

    /// Whether it is about just these cells, so that new ones beside them don't get it.
    fn is_fixed(&self) -> bool {
        matches!(self, CellLook::Merged(_) | CellLook::Comment(_))
    }

    /// Whether a cell can have only one of the two.
    fn is_instead_of(&self, other: &CellLook) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

impl CellMark {
    pub fn has(&self, column: usize) -> bool {
        (self.from..self.to).contains(&column)
    }

    /// Whether it is about the whole sheet.
    pub fn is_all(&self) -> bool {
        self.from == 0 && self.to >= MOST_COLUMNS
    }
}

/// As many columns as Excel has.
pub const MOST_COLUMNS: usize = 16_384;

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
            CellLook::Merged(_)
            | CellLook::Comment(_)
            | CellLook::Width(_)
            | CellLook::Hidden
            | CellLook::Frozen(_)
            | CellLook::Origin(_) => {}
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
        let joins = next.look == last.look && next.from <= last.to && !last.look.is_fixed();
        if joins {
            last.to = last.to.max(next.to);
        }
        joins
    });
}

/// Makes room for `count` cells before the cell `at`. They look like the one before them.
pub fn insert_cells(marks: &mut Vec<CellMark>, at: usize, count: usize) {
    split_origin(marks, at);
    for mark in marks.iter_mut() {
        if matches!(mark.look, CellLook::Origin(_)) {
            if mark.from >= at {
                (mark.from, mark.to) = (mark.from + count, mark.to + count);
            }
            continue;
        }
        let goes_on = mark.to > at || (mark.to == at && !mark.look.is_fixed());
        if mark.from >= at {
            (mark.from, mark.to) = (mark.from + count, mark.to + count);
        } else if goes_on {
            mark.to += count;
        }
    }
    tidy(marks);
}

/// Columns that come from the file side by side are one mark. This makes two of the one that goes across `at`.
fn split_origin(marks: &mut Vec<CellMark>, at: usize) {
    let goes_across = |mark: &&mut CellMark| {
        matches!(mark.look, CellLook::Origin(_)) && mark.from < at && at < mark.to
    };
    let Some(mark) = marks.iter_mut().find(goes_across) else { return };
    let CellLook::Origin(first) = mark.look else { return };
    let look = CellLook::Origin(first + at - mark.from);
    let rest = CellMark { from: at, to: mark.to, look };
    mark.to = at;
    marks.push(rest);
}

/// Makes some cells look like others, which begin with the cell `from` of a row that has the marks `other`.
pub fn copy_looks(marks: &mut Vec<CellMark>, cells: Range<usize>, other: &[CellMark], from: usize) {
    for (from, column) in (from..).zip(cells) {
        let (new, old) = (style_of(other, from), style_of(marks, column));
        for look in old.looks() {
            set_look(marks, column..column + 1, &look, false);
        }
        for look in new.looks() {
            set_look(marks, column..column + 1, &look, true);
        }
    }
}

/// Takes out the marks of some cells.
pub fn remove_cells(marks: &mut Vec<CellMark>, cells: Range<usize>) {
    let count = cells.len();
    split_origin(marks, cells.start);
    split_origin(marks, cells.end);
    let moved = |at: usize| if at >= cells.end { at - count } else { at.min(cells.start) };
    for mark in marks.iter_mut() {
        (mark.from, mark.to) = (moved(mark.from), moved(mark.to));
    }
    marks.retain(|mark| mark.from < mark.to);
    tidy(marks);
}

/// Colors as people write them.
mod color {
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serializer};

    /// A number is easier in a program.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Color {
        Number(u32),
        Words(String),
    }

    pub fn serialize<S: Serializer>(color: &u32, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(&format_args!("#{color:06x}"))
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(from: D) -> Result<u32, D::Error> {
        let color = match Color::deserialize(from)? {
            Color::Number(number) => Some(number),
            Color::Words(words) => {
                let digits = words.strip_prefix('#').filter(|digits| digits.len() == 6);
                digits.and_then(|digits| u32::from_str_radix(digits, 16).ok())
            }
        };
        let color = color.filter(|color| *color <= 0xff_ffff);
        color.ok_or_else(|| D::Error::custom("a color is written like `#ff8800`"))
    }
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
    fn a_comment_stays_with_its_one_cell() {
        let comment = |at| mark(at, at + 1, CellLook::Comment("why?".into()));
        let mut marks = vec![comment(1), comment(2)];
        insert_cells(&mut marks, 2, 1);
        assert_eq!(marks, [comment(1), comment(3)]);
        copy_looks(&mut marks, 1..2, &[mark(0, 1, CellLook::Bold)], 0);
        assert_eq!(comment_on(&marks, 1), Some("why?"));
        remove_cells(&mut marks, 1..2);
        assert_eq!(marks, [comment(2)]);
    }

    #[test]
    fn columns_know_where_they_were_in_the_file() {
        let mut marks = vec![mark(0, 9, CellLook::Origin(0))];
        insert_cells(&mut marks, 2, 1);
        remove_cells(&mut marks, 5..7);
        let columns: Vec<_> = (0..8).map(|column| origin_of(&marks, column)).collect();
        let was = |column| Some(column);
        assert_eq!(columns, [was(0), was(1), None, was(2), was(3), was(6), was(7), was(8)]);
        insert_cells(&mut marks, 0, 1);
        assert_eq!([0, 1].map(|column| origin_of(&marks, column)), [None, was(0)]);
    }

    #[test]
    fn looks_are_short_in_json() {
        let looks = [CellLook::Bold, CellLook::Format("0%".into()), CellLook::Side(Side::Right)];
        let json = serde_json::to_string(&looks).unwrap();
        assert_eq!(json, r#"["bold",{"format":"0%"},{"side":"right"}]"#);
        let color = |json| serde_json::from_str::<CellLook>(json).ok();
        assert_eq!(color(r##"{"ink":"#ff8800"}"##), Some(CellLook::Ink(0xff8800)));
        assert_eq!(color(r#"{"ink":16746496}"#), Some(CellLook::Ink(0xff8800)));
        assert_eq!(color(r#"{"ink":"red"}"#), None);
    }
}

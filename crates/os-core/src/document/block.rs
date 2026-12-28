//! A block of cells in a table: what it is called, and how it is copied.

use super::cells::{cells_of, quoted, rows_of};
use super::{Line, Selection, Spot, text_of};

/// The cells between two corners, with both of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Lines of the file. The last one can be in the middle of a row.
    pub top: usize,
    pub bottom: usize,
    pub left: usize,
    pub right: usize,
}

/// The rows and the columns that a name such as `B2:C5`, `3:4` or `B:C` is about, with the last ones, from 0.
/// `None` for all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    pub rows: Option<(usize, usize)>,
    pub columns: Option<(usize, usize)>,
}

/// Lines of a document that begin with a whole row.
#[derive(Debug, Clone, Copy)]
pub struct Rows<'l> {
    pub lines: &'l [Line],
    /// The place of the first of them.
    pub first: usize,
    /// How many lines the document has.
    pub total: usize,
    pub separator: char,
}

impl Selection {
    /// What is selected in a table. There is always at least one cell.
    pub fn block(&self) -> Block {
        let (from, to) = (self.from, self.to);
        Block {
            top: from.line.min(to.line),
            bottom: from.line.max(to.line),
            left: from.letter.min(to.letter),
            right: from.letter.max(to.letter),
        }
    }
}

impl From<Spot> for Block {
    /// One cell.
    fn from(at: Spot) -> Self {
        Selection::caret(at).block()
    }
}

impl Block {
    pub fn has(&self, at: Spot) -> bool {
        (self.top..=self.bottom).contains(&at.line) && (self.left..=self.right).contains(&at.letter)
    }

    /// The first cell.
    pub fn start(&self) -> Spot {
        Spot { line: self.top, letter: self.left }
    }

    /// The smallest block with both of them.
    pub fn union(&self, other: &Block) -> Block {
        Block {
            top: self.top.min(other.top),
            bottom: self.bottom.max(other.bottom),
            left: self.left.min(other.left),
            right: self.right.max(other.right),
        }
    }

    pub fn touches(&self, other: &Block) -> bool {
        self.top <= other.bottom
            && other.top <= self.bottom
            && self.left <= other.right
            && other.left <= self.right
    }

    /// Such as `B2` or `B2:C5`. The numbers are those of the lines in the file.
    pub fn name(&self) -> String {
        let name = |column, line| format!("{}{}", column_name(column), line + 1);
        let (first, last) = (name(self.left, self.top), name(self.right, self.bottom));
        if first == last { first } else { format!("{first}:{last}") }
    }
}

/// The name that people know from other spreadsheets, such as `B` or `AA`.
pub fn column_name(column: usize) -> String {
    let letter = char::from(b'A' + (column % 26) as u8);
    match column / 26 {
        0 => letter.into(),
        more => column_name(more - 1) + &letter.to_string(),
    }
}

impl Named {
    /// Reads a name. The corners can be in any order, and small letters and `$` do no harm.
    pub fn parse(name: &str) -> Option<Self> {
        let name = name.trim().replace('$', "");
        let (first, last) = name.split_once(':').unwrap_or((&name, &name));
        let (first, last) = (corner(first)?, corner(last)?);
        let both = |first: Option<usize>, last: Option<usize>| match (first, last) {
            (Some(first), Some(last)) => Some(Some((first.min(last), first.max(last)))),
            (None, None) => Some(None),
            _ => None,
        };
        let it = Named { rows: both(first.0, last.0)?, columns: both(first.1, last.1)? };
        (it.rows.is_some() || it.columns.is_some()).then_some(it)
    }
}

/// The row and the column of `B2`, `B` or `2`, from 0.
fn corner(name: &str) -> Option<(Option<usize>, Option<usize>)> {
    let digits = name.find(|sign: char| !sign.is_ascii_alphabetic()).unwrap_or(name.len());
    let (letters, digits) = name.split_at(digits);
    // No spreadsheet has more columns than three letters can name.
    if letters.len() > 3 || digits.len() > 7 || name.is_empty() {
        return None;
    }
    let column = letters.bytes().try_fold(0, |column: usize, letter| {
        Some(column * 26 + usize::from(letter.to_ascii_uppercase() - b'A') + 1)
    })?;
    let row: usize =
        if digits.is_empty() { 0 } else { digits.parse().ok().filter(|row| *row > 0)? };
    Some((row.checked_sub(1), column.checked_sub(1)))
}

/// A text as it is copied from one cell, so that [`Rows::put`] doesn't take it apart.
pub fn as_copied(text: &str) -> String {
    quoted(text, '\t')
}

impl Rows<'_> {
    /// The selected cells as every spreadsheet copies them: a tab between cells, and a line for each row.
    /// `shown` says what a cell of a line shows when that isn't what it says. `None` when not all of the selection
    /// is here.
    pub fn copy(
        &self,
        selection: Selection,
        shown: impl Fn(usize, usize) -> Option<String>,
    ) -> Option<String> {
        let block = selection.block();
        let (top, bottom) = self.inside(block)?;
        let rows = rows_of(self.lines, self.separator);
        let rows = rows.into_iter().filter(|row| row.end > top && row.start <= bottom);
        let copied = rows.map(|row| {
            let line = self.first + row.start;
            let cells = cells_of(&text_of(&self.lines[row]), self.separator).into_iter();
            let cells = cells.enumerate().skip(block.left).take(block.right - block.left + 1);
            let cells = cells.map(|(column, cell)| as_copied(&shown(line, column).unwrap_or(cell)));
            cells.collect::<Vec<_>>().join("\t")
        });
        Some(copied.collect::<Vec<_>>().join("\n"))
    }

    /// The first and the last line of a block, counted from the first line that is here.
    fn inside(&self, block: Block) -> Option<(usize, usize)> {
        let (top, bottom) =
            (block.top.checked_sub(self.first)?, block.bottom.checked_sub(self.first)?);
        (bottom < self.lines.len()).then_some((top, bottom))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(from: (usize, usize), to: (usize, usize)) -> Selection {
        let spot = |(line, letter)| Spot { line, letter };
        Selection { from: spot(from), to: spot(to) }
    }

    #[test]
    fn columns_have_the_names_that_people_know() {
        assert_eq!([0, 25, 26, 701, 702].map(column_name), ["A", "Z", "AA", "ZZ", "AAA"]);
        assert_eq!(block((4, 2), (1, 1)).block().name(), "B2:C5");
    }

    #[test]
    fn names_are_read_in_every_form() {
        let read = |name| Named::parse(name).map(|it| (it.rows, it.columns));
        assert_eq!(read("B2"), Some((Some((1, 1)), Some((1, 1)))));
        assert_eq!(read("$c$5:b2"), Some((Some((1, 4)), Some((1, 2)))));
        assert_eq!(read("3:4"), Some((Some((2, 3)), None)));
        assert_eq!(read(" AA:B "), Some((None, Some((1, 26)))));
        for wrong in ["", ":", "B0", "2B", "B:3", "B2:C", "Prices", "A1:B2:C3", "é1"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}

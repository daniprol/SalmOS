//! A block of cells in a table: what it is called, how it is copied, and how others take its place.

use super::cells::{cells_of, quoted, rows_of, with_cell};
use super::line::rewritten;
use super::{Line, LineKind, Selection, Spot, Step, lines_of, text_of};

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

    /// The step that puts copied cells in the place of the selected ones, and what is selected afterwards. One
    /// text goes into all of them. Several begin in the first one, and take as much room as they need, also
    /// below the last row. `None` when not all of these rows are here. The step has the same lines twice when
    /// nothing changes.
    pub fn put(&self, selection: Selection, copied: &str) -> Option<(Step, Selection)> {
        let block = selection.block();
        let (top, bottom) = (block.top.checked_sub(self.first)?, block.bottom - self.first);
        let has_end = self.first + self.lines.len() == self.total;
        let new = copied_cells(copied);
        let rows = rows_of(self.lines, self.separator);
        // Each line below the last one is an empty row.
        let row_at = |line: usize| match line.checked_sub(self.lines.len()) {
            Some(below) => has_end.then_some(rows.len() + below),
            None => rows.iter().position(|row| row.contains(&line)),
        };
        let (from, last) = (row_at(top)?, row_at(bottom)?);
        let one = new.iter().flatten().count() == 1;
        let end = match one {
            // There is nothing to empty.
            true if new[0][0].is_empty() => (last + 1).min(rows.len()),
            true => last + 1,
            false => from + new.len(),
        };
        if end > rows.len() && !has_end {
            return None;
        }
        // The rows between the last one and the first new one.
        let between = if end > from { from.saturating_sub(rows.len()) } else { 0 };
        // A row of a book stays one when it is new or empty.
        let kind = self.lines.first().map(|line| line.kind).unwrap_or_default();
        let empty = [Line { kind, ..Line::default() }];
        let mut after = vec![empty[0].clone(); between];
        for index in from..end {
            let old = rows.get(index).map_or(&empty[..], |row| &self.lines[row.clone()]);
            let row = text_of(old);
            let new = match one {
                true => self.filled(row, block, &new[0][0]),
                false => (block.left..)
                    .zip(&new[index - from])
                    .fold(row, |row, (column, text)| with_cell(&row, self.separator, column, text)),
            };
            after.extend(rewritten(old, &new));
        }
        let start = rows.get(from).map_or(self.lines.len(), |row| row.start);
        let old_end = rows.get(end.max(1) - 1).map_or(self.lines.len(), |row| row.end);
        let old = self.lines[start..old_end.max(start)].to_vec();
        // The empty line at the end is the line break of the last row, and the place for the next one.
        let is_empty = |line: Option<&Line>| {
            line.is_some_and(|line| line.text.is_empty() && line.kind == LineKind::Plain)
        };
        let was_last = has_end && old_end >= self.lines.len() && is_empty(self.lines.last());
        if was_last && !after.is_empty() && !is_empty(after.last()) {
            after.push(Line::default());
        }
        let selection = match one {
            true => selection,
            false => {
                let columns = new.iter().map(Vec::len).max().unwrap_or(1);
                let from = Spot { line: block.top, letter: block.left };
                let line = block.top + new.len() - 1;
                Selection { from, to: Spot { line, letter: block.left + columns - 1 } }
            }
        };
        Some((Step::Lines { at: self.first + start, old, new: after }, selection))
    }

    /// The row with this text in all cells of a block.
    fn filled(&self, row: String, block: Block, text: &str) -> String {
        // Emptying cells that are not there would only add separators.
        let has = cells_of(&row, self.separator).len();
        let end = if text.is_empty() { has.min(block.right + 1) } else { block.right + 1 };
        (block.left..end).fold(row, |row, column| with_cell(&row, self.separator, column, text))
    }

    /// The first and the last line of a block, counted from the first line that is here.
    fn inside(&self, block: Block) -> Option<(usize, usize)> {
        let (top, bottom) =
            (block.top.checked_sub(self.first)?, block.bottom.checked_sub(self.first)?);
        (bottom < self.lines.len()).then_some((top, bottom))
    }
}

/// What was copied in a table, here or in another program.
fn copied_cells(copied: &str) -> Vec<Vec<String>> {
    let lines = lines_of(copied.strip_suffix('\n').unwrap_or(copied));
    let rows = rows_of(&lines, '\t').into_iter();
    rows.map(|row| cells_of(&text_of(&lines[row]), '\t')).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(from: (usize, usize), to: (usize, usize)) -> Selection {
        let spot = |(line, letter)| Spot { line, letter };
        Selection { from: spot(from), to: spot(to) }
    }

    fn rows(lines: &[Line]) -> Rows<'_> {
        Rows { lines, first: 0, total: lines.len(), separator: ',' }
    }

    /// The file and the name of what is selected, after `copied` took the place of a block.
    fn put(text: &str, selection: Selection, copied: &str) -> (String, String) {
        let mut lines = lines_of(text);
        let (step, selection) = rows(&lines).put(selection, copied).unwrap();
        step.apply(&mut lines).unwrap();
        (text_of(&lines), selection.block().name())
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

    #[test]
    fn one_text_fills_all_selected_cells() {
        let after = |text, copied| put(text, block((0, 1), (1, 2)), copied).0;
        assert_eq!(after("a,b,c,d\ne\nf", "x"), "a,x,x,d\ne,x,x\nf");
        assert_eq!(after("a,b,c,d\ne\nf", ""), "a,,,d\ne\nf", "no new separators");
    }

    #[test]
    fn copied_cells_take_the_room_they_need() {
        let copied = "1\t\"2\n3\"\n4\t5,6\n";
        let (text, name) = put("a,b\nc,d", block((1, 1), (1, 1)), copied);
        assert_eq!((&*text, &*name), ("a,b\nc,1,\"2\n3\"\n,4,\"5,6\"", "B2:C3"));
    }

    #[test]
    fn a_file_keeps_its_last_line_break() {
        let last = block((1, 0), (1, 0));
        assert_eq!(put("a\n", last, "b").0, "a\nb\n");
        assert_eq!(put("a\nb", last, "c").0, "a\nc");
    }

    #[test]
    fn there_is_room_below_the_last_row() {
        assert_eq!(put("a,b\n", block((3, 1), (3, 1)), "x").0, "a,b\n\n\n,x\n");
        assert_eq!(put("a,b", block((1, 0), (2, 0)), "x").0, "a,b\nx\nx");
        assert_eq!(put("a", block((2, 0), (2, 0)), "1\n2").0, "a\n\n1\n2");
        assert_eq!(put("a\n", block((0, 0), (9, 0)), "").0, "\n");
        assert_eq!(put("a\n", block((5, 0), (9, 0)), "").0, "a\n");
    }

    #[test]
    fn what_is_copied_can_be_put_back() {
        let text = "a,\"x\ty\",\"two\nlines\"\n\"say \"\"hi\"\"\",,c";
        let lines = lines_of(text);
        let all = block((0, 0), (2, 2));
        let copied = rows(&lines).copy(all, |_, _| None).unwrap();
        assert_eq!(copied, "a\t\"x\ty\"\t\"two\nlines\"\n\"say \"\"hi\"\"\"\t\tc");
        assert_eq!(put(text, all, &copied).0, text);
        let (new, _) = put("", block((0, 0), (0, 0)), &copied);
        assert_eq!(rows(&lines_of(&new)).copy(all, |_, _| None).unwrap(), copied);
    }

    #[test]
    fn rows_that_are_not_here_are_not_guessed() {
        let lines = lines_of("a\nb");
        let part = Rows { first: 10, total: 50, ..rows(&lines) };
        assert!(part.copy(block((9, 0), (10, 0)), |_, _| None).is_none());
        assert!(part.put(block((11, 0), (11, 0)), "x\ny").is_none());
        let (step, _) = part.put(block((11, 0), (11, 0)), "x").unwrap();
        assert!(matches!(step, Step::Lines { at: 11, .. }));
    }
}

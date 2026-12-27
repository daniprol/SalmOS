//! A block of cells in a table: what it is called, how it is copied, and how others take its place.

use super::cells::{cells_of, quoted, rows_of, with_cell};
use super::{Line, Selection, Spot, Step, lines_of, text_of};

/// The cells between two corners, with both of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    /// Lines of the file. The last one can be in the middle of a row.
    pub top: usize,
    pub bottom: usize,
    pub left: usize,
    pub right: usize,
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

impl Block {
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

/// A text as it is copied from one cell, so that [`Rows::put`] doesn't take it apart.
pub fn as_copied(text: &str) -> String {
    quoted(text, '\t')
}

impl Rows<'_> {
    /// The selected cells as every spreadsheet copies them: a tab between cells, and a line for each row.
    /// `None` when not all of the selection is here.
    pub fn copy(&self, selection: Selection) -> Option<String> {
        let block = selection.block();
        let (top, bottom) = self.inside(block)?;
        let rows = rows_of(self.lines, self.separator);
        let rows = rows.into_iter().filter(|row| row.end > top && row.start <= bottom);
        let copied = rows.map(|row| {
            let cells = cells_of(&text_of(&self.lines[row]), self.separator);
            let cells = cells.iter().skip(block.left).take(block.right - block.left + 1);
            cells.map(|cell| as_copied(cell)).collect::<Vec<_>>().join("\t")
        });
        Some(copied.collect::<Vec<_>>().join("\n"))
    }

    /// The step that puts copied cells in the place of the selected ones, and what is selected afterwards. One
    /// text goes into all of them. Several begin in the first one, and take as much room as they need.
    /// `None` when not all of these rows are here. The step has the same lines twice when nothing changes.
    pub fn put(&self, selection: Selection, copied: &str) -> Option<(Step, Selection)> {
        let block = selection.block();
        let (top, bottom) = self.inside(block)?;
        let new = copied_cells(copied);
        let rows = rows_of(self.lines, self.separator);
        let from = rows.iter().position(|row| row.contains(&top))?;
        let one = new.iter().flatten().count() == 1;
        let count = match one {
            true => rows[from..].iter().take_while(|row| row.start <= bottom).count(),
            false => new.len(),
        };
        let has_end = self.first + self.lines.len() == self.total;
        if from + count > rows.len() && !has_end {
            return None;
        }
        let mut after = Vec::new();
        for index in 0..count {
            let row = rows.get(from + index).map(|row| text_of(&self.lines[row.clone()]));
            let row = row.unwrap_or_default();
            after.extend(lines_of(&match one {
                true => self.filled(row, block, &new[0][0]),
                false => (block.left..)
                    .zip(&new[index])
                    .fold(row, |row, (column, text)| with_cell(&row, self.separator, column, text)),
            }));
        }
        let start = rows[from].start;
        let end = rows.get(from + count - 1).map_or(self.lines.len(), |row| row.end);
        let old = self.lines[start..end].to_vec();
        // The empty line at the end is the line break of the last row, and the place for the next one.
        let is_empty = |line: Option<&Line>| line.is_some_and(|line| line.text.is_empty());
        if has_end && end == self.lines.len() && is_empty(old.last()) && !is_empty(after.last()) {
            after.push(Line::default());
        }
        let at = self.first + start;
        let selection = match one {
            true => selection,
            false => {
                let columns = new.iter().map(Vec::len).max().unwrap_or(1);
                let to = Spot { line: at + count - 1, letter: block.left + columns - 1 };
                Selection { from: Spot { line: at, letter: block.left }, to }
            }
        };
        Some((Step::Lines { at, old, new: after }, selection))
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
    fn what_is_copied_can_be_put_back() {
        let text = "a,\"x\ty\",\"two\nlines\"\n\"say \"\"hi\"\"\",,c";
        let lines = lines_of(text);
        let all = block((0, 0), (2, 2));
        let copied = rows(&lines).copy(all).unwrap();
        assert_eq!(copied, "a\t\"x\ty\"\t\"two\nlines\"\n\"say \"\"hi\"\"\"\t\tc");
        assert_eq!(put(text, all, &copied).0, text);
        let (new, _) = put("", block((0, 0), (0, 0)), &copied);
        assert_eq!(rows(&lines_of(&new)).copy(all).unwrap(), copied);
    }

    #[test]
    fn rows_that_are_not_here_are_not_guessed() {
        let lines = lines_of("a\nb");
        let part = Rows { first: 10, total: 50, ..rows(&lines) };
        assert!(part.copy(block((9, 0), (10, 0))).is_none());
        assert!(part.put(block((11, 0), (11, 0)), "x\ny").is_none());
        let (step, _) = part.put(block((11, 0), (11, 0)), "x").unwrap();
        assert!(matches!(step, Step::Lines { at: 11, .. }));
    }
}

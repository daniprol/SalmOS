//! How copied cells take the place of those selected in a table.

use std::ops::Range;

use super::block::Block;
use super::cells::{cells_of, rows_of, with_cell};
use super::line::rewritten;
use super::{Line, LineKind, Rows, Selection, Spot, Step, lines_of, text_of};

impl Rows<'_> {
    /// The step that puts copied cells in the place of the selected ones, and what is selected afterwards. One
    /// text goes into all of them. Several begin in the first one, and take as much room as they need, also
    /// below the last row. `None` when not all of these rows are here. The step has the same lines twice when
    /// nothing changes.
    pub fn put(&self, selection: Selection, copied: &str) -> Option<(Step, Selection)> {
        let block = selection.block();
        let new = copied_cells(copied);
        let one = new.iter().flatten().count() == 1;
        let rows = rows_of(self.lines, self.separator);
        let (from, end) = self.rows_to_replace(&rows, block, &new, one)?;
        let mut after = self.new_rows(&rows, from..end, block, &new, one);
        let start = rows.get(from).map_or(self.lines.len(), |row| row.start);
        let old_end = rows.get(end.max(1) - 1).map_or(self.lines.len(), |row| row.end);
        let old = self.lines[start..old_end.max(start)].to_vec();
        // The empty line at the end is the line break of the last row, and the place for the next one.
        let is_empty = |line: Option<&Line>| {
            line.is_some_and(|line| line.text.is_empty() && line.kind == LineKind::Plain)
        };
        let was_last = self.has_end() && old_end >= self.lines.len() && is_empty(self.lines.last());
        if was_last && !after.is_empty() && !is_empty(after.last()) {
            after.push(Line::default());
        }
        let selection = if one { selection } else { selection_after(block, &new) };
        Some((Step::Lines { at: self.first + start, old, new: after }, selection))
    }

    /// Whether the last of these lines is the last one of the document.
    fn has_end(&self) -> bool {
        self.first + self.lines.len() == self.total
    }

    /// The first row that the copied cells go into, and the row after the last one. Rows can be below the last
    /// one when the document ends here. `None` when they would need rows that are not here.
    fn rows_to_replace(
        &self,
        rows: &[Range<usize>],
        block: Block,
        new: &[Vec<String>],
        one: bool,
    ) -> Option<(usize, usize)> {
        let (top, bottom) = (block.top.checked_sub(self.first)?, block.bottom - self.first);
        // Each line below the last one is an empty row.
        let row_at = |line: usize| match line.checked_sub(self.lines.len()) {
            Some(below) => self.has_end().then_some(rows.len() + below),
            None => rows.iter().position(|row| row.contains(&line)),
        };
        let (from, last) = (row_at(top)?, row_at(bottom)?);
        let end = if !one {
            from + new.len()
        } else if new[0][0].is_empty() {
            // There is nothing to empty below the last row.
            (last + 1).min(rows.len())
        } else {
            last + 1
        };
        if end > rows.len() && !self.has_end() {
            return None;
        }
        Some((from, end))
    }

    /// The rows `wanted` with the copied cells in them. When they begin below the last row, empty rows come first.
    fn new_rows(
        &self,
        rows: &[Range<usize>],
        wanted: Range<usize>,
        block: Block,
        new: &[Vec<String>],
        one: bool,
    ) -> Vec<Line> {
        // The rows between the last one and the first new one.
        let between =
            if wanted.end > wanted.start { wanted.start.saturating_sub(rows.len()) } else { 0 };
        // A row of a book stays one when it is new or empty.
        let kind = self.lines.first().map(|line| line.kind).unwrap_or_default();
        let empty = [Line { kind, ..Line::default() }];
        let mut after = vec![empty[0].clone(); between];
        for index in wanted.clone() {
            let old = rows.get(index).map_or(&empty[..], |row| &self.lines[row.clone()]);
            let mut row = text_of(old);
            if one {
                row = self.filled(row, block, &new[0][0]);
            } else {
                // The copied row that goes here, cell by cell from the left column of the block.
                for (column, text) in (block.left..).zip(&new[index - wanted.start]) {
                    row = with_cell(&row, self.separator, column, text);
                }
            }
            after.extend(rewritten(old, &row));
        }
        after
    }

    /// The row with this text in all cells of a block.
    fn filled(&self, row: String, block: Block, text: &str) -> String {
        // Emptying cells that are not there would only add separators.
        let has = cells_of(&row, self.separator).len();
        let end = if text.is_empty() { has.min(block.right + 1) } else { block.right + 1 };
        (block.left..end).fold(row, |row, column| with_cell(&row, self.separator, column, text))
    }
}

/// What is selected after several cells were put into a block: all of them, beginning in its first cell.
fn selection_after(block: Block, new: &[Vec<String>]) -> Selection {
    let columns = new.iter().map(Vec::len).max().unwrap_or(1);
    let from = Spot { line: block.top, letter: block.left };
    let line = block.top + new.len() - 1;
    Selection { from, to: Spot { line, letter: block.left + columns - 1 } }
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

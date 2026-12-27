//! Cells of a book that are several in one, such as a title over all columns. Only the first of them has words.

use super::cells::cells_of;
use super::looks::CellLook;
use super::{Block, Line, Seen, Spot, Step};

/// The large cells whose first rows are among these. The first line has the number `first`.
pub fn large_cells(lines: &[Line], first: usize) -> Vec<Block> {
    let mut blocks = Vec::new();
    for (top, line) in (first..).zip(lines) {
        for mark in &line.cells {
            if let CellLook::Merged(rows) = mark.look {
                let (bottom, right) = (top + rows.max(1) - 1, mark.to.max(1) - 1);
                blocks.push(Block { top, bottom, left: mark.from, right });
            }
        }
    }
    blocks
}

/// The large cell that a step would write behind, where nobody sees it.
pub fn written_behind(lines: &[Line], first: usize, step: &Step, separator: char) -> Option<Block> {
    let Step::Lines { at, old, new } = step;
    let larges = large_cells(lines, first);
    for (index, line) in new.iter().enumerate() {
        let touched = |large: &&Block| (large.top..=large.bottom).contains(&(at + index));
        let mut touched = larges.iter().filter(touched).peekable();
        if touched.peek().is_none() {
            continue;
        }
        let was = old.get(index).map(|line| cells_of(&line.text, separator)).unwrap_or_default();
        let is = cells_of(&line.text, separator);
        let is_written = |large: &&Block| {
            (large.left..=large.right).any(|letter| {
                let cell = is.get(letter).filter(|cell| !cell.is_empty());
                let is_first = Spot { line: at + index, letter } == large.start();
                !is_first && cell.is_some() && cell != was.get(letter)
            })
        };
        if let Some(large) = touched.find(is_written) {
            return Some(*large);
        }
    }
    None
}

impl Seen {
    /// The large cells of a book, as far as their first rows are here.
    pub fn large_cells(&self) -> Vec<Block> {
        large_cells(&self.lines, self.first)
    }
}

#[cfg(test)]
mod tests {
    use super::super::LineKind;
    use super::super::cells::CELL;
    use super::super::looks::CellMark;
    use super::*;

    #[test]
    fn only_the_first_of_the_cells_can_have_words() {
        let row = |text: &str| Line {
            kind: LineKind::Row,
            ..Line::from(&*text.replace("|", &CELL.to_string()))
        };
        let mut lines = vec![row("a"), row("title||x"), row("")];
        lines[1].cells = vec![CellMark { from: 0, to: 2, look: CellLook::Merged(2) }];
        let large = Block { top: 6, bottom: 7, left: 0, right: 1 };
        assert_eq!(large_cells(&lines, 5), [large]);
        let written = |at: usize, text: &str| {
            let step = Step::Lines { at, old: vec![lines[at - 5].clone()], new: vec![row(text)] };
            written_behind(&lines, 5, &step, CELL)
        };
        assert_eq!(written(5, "a|b"), None);
        assert_eq!(written(6, "other||y"), None);
        assert_eq!(written(6, "title|b|x"), Some(large));
        assert_eq!(written(7, "b"), Some(large));
        assert_eq!(written(7, "||c"), None);
    }
}

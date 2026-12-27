//! What others changed between two looks at a document, and where a place in it is afterwards.

use os_core::document::cells::cells_of;
use os_core::{Edit, Line, Seen, Spot};

/// The lines `gone` lines from `at` on were replaced by `added` others.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Change {
    at: usize,
    gone: usize,
    added: usize,
}

/// What changed between two looks. `None` when the widget only got other lines of the same text.
pub(super) fn change(old: &Seen, new: &Seen) -> Option<Change> {
    // The OS keeps the same lines in the widget when others come or go above them.
    let more = new.total as isize - old.total as isize;
    if new.first as isize - old.first as isize == more && more != 0 {
        let gone = more.min(0).unsigned_abs();
        let at = old.first.min(new.first);
        return Some(Change { at, gone, added: more.max(0).unsigned_abs() });
    }
    let start = old.first.max(new.first);
    let end = |seen: &Seen| seen.first + seen.lines.len();
    let same = |at: usize, now: usize| old.line(at).is_some_and(|it| Some(it) == new.line(now));
    let at = (start..end(old).min(end(new))).find(|at| !same(*at, *at));
    let at = at.unwrap_or(end(old).min(end(new)));
    // The text after the change, from the last line that both have.
    let mut last = end(old).min(end(new).saturating_add_signed(-more));
    let least = at.max(at.saturating_add_signed(-more));
    while last > least && same(last - 1, (last - 1).saturating_add_signed(more)) {
        last -= 1;
    }
    let last = last.max(least);
    let change = Change { at, gone: last - at, added: last.saturating_add_signed(more) - at };
    (change.gone != 0 || change.added != 0).then_some(change)
}

impl Change {
    pub(super) fn moved_line(&self, line: usize) -> usize {
        match line {
            _ if line < self.at => line,
            _ if line >= self.at + self.gone => line - self.gone + self.added,
            _ => line.min(self.at + self.added.saturating_sub(1)),
        }
    }

    pub(super) fn moved(&self, spot: Spot, old: &Seen, new: &Seen) -> Spot {
        let is_inside = (self.at..self.at + self.gone).contains(&spot.line);
        let mut line = self.moved_line(spot.line);
        if is_inside && self.gone != self.added {
            // Others may have changed this line and also added some above it. Then it is the same one counted
            // from below, and it still says nearly the same.
            let from_below = (spot.line + self.added).saturating_sub(self.gone).max(self.at);
            let same = |line| match old.line(spot.line).zip(new.line(line)) {
                Some((old, new)) => {
                    old.letters() - Edit::between(&old.text, &new.text).removed.min(old.letters())
                }
                None => 0,
            };
            if same(from_below) > same(line) {
                line = from_below;
            }
        }
        let texts =
            old.line(spot.line).zip(new.line(line)).filter(|_| is_inside && new.table.is_none());
        let letter = texts.map_or(spot.letter, |(old, new)| {
            Edit::between(&old.text, &new.text).moved_caret(spot.letter)
        });
        Spot { line, letter }
    }

    /// Where the changed text ends, for whoever took back a change.
    pub(super) fn end(&self, old: &Seen, new: &Seen) -> Spot {
        if self.added == 0 {
            return Spot { line: self.at.min(new.total.saturating_sub(1)), letter: 0 };
        }
        let line = self.at + self.added - 1;
        let text = |line: Option<&Line>| line.map_or(String::new(), |line| line.text.clone());
        let now = text(new.line(line));
        if let Some(table) = &new.table {
            let cells = |text: &str| cells_of(text, table.separator);
            let (was, now) = (cells(&text(old.line(line))), cells(&now));
            let same = was.iter().zip(&now).take_while(|(was, now)| was == now).count();
            return Spot { line, letter: if self.gone == 0 { 0 } else { same.min(now.len() - 1) } };
        }
        let letter = match self.gone {
            0 => now.chars().count(),
            gone => {
                let edit = Edit::between(&text(old.line(self.at + gone - 1)), &now);
                edit.at + edit.added.len()
            }
        };
        Spot { line, letter }
    }
}

#[cfg(test)]
mod tests {
    use os_core::document::lines_of;

    use super::*;

    fn seen(first: usize, text: &str, total: usize) -> Seen {
        Seen { first, lines: lines_of(text), total, ..Seen::default() }
    }

    #[test]
    fn a_change_is_found_in_the_lines_that_both_looks_have() {
        let old = seen(0, "a\nb\nc", 3);
        let found = |new: &Seen| change(&old, new).map(|it| (it.at, it.gone, it.added));
        assert_eq!(found(&old), None);
        assert_eq!(found(&seen(0, "a\nx\nb\nc", 4)), Some((1, 0, 1)));
        assert_eq!(found(&seen(0, "a\nc", 2)), Some((1, 1, 0)));
        assert_eq!(found(&seen(0, "a\nx\ny\nc", 4)), Some((1, 1, 2)));
        assert_eq!(found(&seen(0, "a\nb\nc\nd", 4)), Some((3, 0, 1)));
        assert_eq!(found(&seen(0, "a\na\nb\nc", 4)), Some((1, 0, 1)));
    }

    #[test]
    fn a_part_of_a_long_document_can_move_and_change() {
        let old = seen(10, "a\nb\nc\nd", 100);
        let found = |new: &Seen| change(&old, new).map(|it| (it.at, it.gone, it.added));
        // It scrolled.
        assert_eq!(found(&seen(12, "c\nd\ne\nf", 100)), None);
        // Two lines came far above it, and then in the middle of it.
        assert_eq!(found(&seen(12, "a\nb\nc\nd", 102)), Some((10, 0, 2)));
        assert_eq!(found(&seen(10, "a\nx\ny\nb", 102)), Some((11, 0, 2)));
        assert_eq!(found(&seen(10, "a\nc\nd\ne", 99)), Some((11, 1, 0)));
    }

    #[test]
    fn a_caret_stays_at_its_letter() {
        let (old, new) = (seen(0, "a\nsome words\nc", 3), seen(0, "new\na\nsome words\nc", 4));
        let it = change(&old, &new).unwrap();
        let spot = |line, letter| Spot { line, letter };
        assert_eq!(it.moved(spot(1, 3), &old, &new), spot(2, 3));
        let new = seen(0, "a\nsome more words\nc", 3);
        let it = change(&old, &new).unwrap();
        assert_eq!(it.moved(spot(1, 7), &old, &new), spot(1, 12));
        assert_eq!(it.moved(spot(1, 2), &old, &new), spot(1, 2));
        assert_eq!(it.end(&old, &new), spot(1, 10));
        let new = seen(0, "new\nb\nsome more words\nc", 4);
        let it = change(&old, &new).unwrap();
        assert_eq!(it.moved(spot(1, 7), &old, &new), spot(2, 12), "both at once");
    }
}

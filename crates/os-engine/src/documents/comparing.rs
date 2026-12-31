//! What is different between two open documents, such as a file and the same one in an agent's copy. It comes from
//! the two texts each time, so it is right after every key, whoever pressed it.

use std::ops::Range;
use std::time::Duration;

use os_core::document::Places;
use os_core::{Changed, Line, Seen, Selection, Spot, Step, tr_with};
use similar::{DiffTag, TextDiff};

/// After this the comparison gets rougher, but not wrong. It happens for every key.
const TIME_LIMIT: Duration = Duration::from_millis(50);
/// How many lines that are gone show in one place.
const MOST_OLD: usize = 200;

/// Lines of the older version, and what stands in their place now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Change {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

pub(crate) fn changes(old: &[Line], new: &[Line]) -> Vec<Change> {
    let texts = |lines| <[Line]>::iter(lines).map(|line| &*line.text).collect::<Vec<&str>>();
    let (old, new) = (texts(old), texts(new));
    let diff = TextDiff::configure().timeout(TIME_LIMIT).diff_slices(&old, &new);
    let mut changes: Vec<Change> = Vec::new();
    for op in diff.ops().iter().filter(|op| op.tag() != DiffTag::Equal) {
        let (old, new) = (op.old_range(), op.new_range());
        match changes.last_mut().filter(|it| (it.old.end, it.new.end) == (old.start, new.start)) {
            Some(last) => (last.old.end, last.new.end) = (old.end, new.end),
            None => changes.push(Change { old, new }),
        }
    }
    changes
}

impl Change {
    /// Its new lines, or the place where lines are gone.
    fn selection(&self, lines: &[Line]) -> Selection {
        let end_of = |line: usize| Spot { line, letter: lines[line].text.chars().count() };
        if self.new.is_empty() {
            let is_at_end = self.new.start >= lines.len();
            return Selection::caret(if is_at_end {
                end_of(lines.len().saturating_sub(1))
            } else {
                Spot { line: self.new.start, letter: 0 }
            });
        }
        Selection { from: Spot { line: self.new.start, letter: 0 }, to: end_of(self.new.end - 1) }
    }

    fn touches(&self, selection: Selection, lines: &[Line]) -> bool {
        let ((from, to), (first, last)) = (selection.ends(), self.selection(lines).ends());
        from.line <= last.line && first.line <= to.line
    }
}

/// The changes in the lines that a widget gets.
pub(super) fn changes_seen(old: &[Line], new: &[Line], seen: &Seen) -> Vec<Changed> {
    let end = seen.first + seen.lines.len();
    let is_seen = |it: &Change| it.new.start <= end && it.new.end >= seen.first;
    let changed = |it: Change| {
        let mut lines: Vec<String> =
            old[it.old.clone()].iter().take(MOST_OLD).map(|line| line.text.clone()).collect();
        if it.old.len() > MOST_OLD {
            let more = it.old.len() - MOST_OLD;
            lines.push(tr_with("{count} more lines are not shown", &[("count", &more)]));
        }
        Changed { at: it.new.start, count: it.new.len(), old: lines }
    };
    changes(old, new).into_iter().filter(is_seen).map(changed).collect()
}

/// The change after a place, or the one before it, and never the one where somebody is. After the last one comes the
/// first.
pub(super) fn places_of_changes(old: &[Line], new: &[Line], from: Selection, back: bool) -> Places {
    let all: Vec<Selection> = changes(old, new).iter().map(|it| it.selection(new)).collect();
    let (start, end) = from.ends();
    let next = if back {
        all.iter().rposition(|it| it.to < start).or(all.len().checked_sub(1))
    } else {
        all.iter().position(|it| it.from > end).or((!all.is_empty()).then_some(0))
    };
    Places { total: all.len(), next: next.map(|index| (index, all[index])) }
}

/// The steps that give back the older lines: everywhere, or only where something is selected. The last lines come
/// first, so that the others stay where they are.
pub(super) fn steps_back(old: &[Line], new: &[Line], at: Option<Selection>) -> Vec<Step> {
    let changes = changes(old, new).into_iter().rev();
    let chosen = changes.filter(|it| at.is_none_or(|at| it.touches(at, new)));
    let step = |it: Change| Step::Lines {
        at: it.new.start,
        old: new[it.new].to_vec(),
        new: old[it.old].to_vec(),
    };
    chosen.map(step).collect()
}

#[cfg(test)]
mod tests {
    use os_core::document::{lines_of, text_of};

    use super::*;

    fn at(line: usize) -> Selection {
        Selection::caret(Spot { line, letter: 0 })
    }

    /// The first line of each change that somebody gets to, one after the other.
    fn way(old: &str, new: &str, back: bool) -> Vec<usize> {
        let (old, new) = (lines_of(old), lines_of(new));
        let mut place = at(usize::MAX);
        let mut way = Vec::new();
        for _ in 0..4 {
            let next = places_of_changes(&old, &new, place, back).next;
            place = Selection::caret(next.unwrap().1.from);
            way.push(place.from.line);
        }
        way
    }

    #[test]
    fn somebody_goes_from_change_to_change_and_starts_again_after_the_last() {
        // The first line is new, two are written over, and one is gone at the end.
        let (old, new) = ("a\nb\nc\nd\ne", "0\na\nB\nC\nd");
        assert_eq!(way(old, new, false), [0, 2, 4, 0]);
        assert_eq!(way(old, new, true), [4, 2, 0, 4]);
        assert_eq!(places_of_changes(&lines_of(old), &lines_of(old), at(0), false).next, None);
    }

    #[test]
    fn one_change_or_all_can_be_taken_back() {
        let (old, new) = ("a\nb\nc\nd\ne", "0\na\nB\nC\nd");
        let back = |place| {
            let mut lines = lines_of(new);
            for step in steps_back(&lines_of(old), &lines_of(new), place) {
                step.apply(&mut lines).unwrap();
            }
            text_of(&lines)
        };
        assert_eq!(back(None), old);
        assert_eq!(back(Some(at(3))), "0\na\nb\nc\nd");
        assert_eq!(back(Some(at(4))), "0\na\nB\nC\nd\ne");
        assert_eq!(back(Some(at(1))), new, "this line is the same");
    }

    #[test]
    fn a_widget_gets_only_the_changes_around_its_lines() {
        let old: Vec<Line> = (0..1000).map(|it| Line::from(&*it.to_string())).collect();
        let mut new = old.clone();
        new[10] = Line::from("x");
        new.drain(500..900);
        let seen = Seen { first: 450, lines: new[450..520].to_vec(), ..Seen::default() };
        let changes = changes_seen(&old, &new, &seen);
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].at, changes[0].count, changes[0].old.len()), (500, 0, MOST_OLD + 1));
    }
}

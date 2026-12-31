//! What an agent did to the lines of a file: the paragraphs of a letter, the rows of a sheet.

use std::ops::Range;

use os_core::document::cells::cells_of;
use os_core::document::sheets::{is_book, separator_in};
use os_core::document::text_of;
use os_core::{Line, LineKind, MarkKind};

use super::comparing::cell_kind;
use super::pieces::{are_alike, pieces};
use crate::documents::{Change, changes, is_table};

/// More new lines than this are marked in groups.
const MOST_ALONE: usize = 60;
/// More lines that changed at one place are not compared one by one.
const MOST_PAIRED: usize = 400;

/// Something that an agent did to some lines.
#[derive(Debug, Clone, PartialEq)]
pub struct LineDifference {
    pub kind: MarkKind,
    /// The first of its lines, or the one before which something is gone.
    pub at: usize,
    /// What the lines say now. None when they are gone.
    pub new: Vec<Line>,
    pub old: Vec<Line>,
    /// Letters or columns of a single line.
    pub part: Option<(usize, usize)>,
    /// What stands between the cells of a line. Then the part is about columns.
    pub cells: Option<char>,
    /// Of lines that are gone: the texts before and after their place. It is found by them.
    pub around: [Option<String>; 2],
}

/// What stands between the cells of a file with a table. `None` for a text.
pub fn separator_for(path: &str, lines: &[Line]) -> Option<char> {
    (is_table(path) || is_book(lines)).then(|| separator_in(lines))
}

pub fn line_differences(path: &str, old: &[Line], new: &[Line]) -> Vec<LineDifference> {
    let separator = separator_for(path, new);
    let mut found = Vec::new();
    for Change { old: was, new: is } in changes(old, new) {
        let (gone, fresh) = (&old[was], &new[is.clone()]);
        let mut left = 0;
        let mut alone = Vec::new();
        for (index, line) in fresh.iter().enumerate() {
            let twin =
                twin_of(line, &gone[left..], separator).filter(|_| fresh.len() <= MOST_PAIRED);
            let Some(twin) = twin.map(|twin| left + twin) else {
                alone.push(is.start + index);
                continue;
            };
            add_gone(&gone[left..twin], is.start + index, &mut found);
            add_changed(&gone[twin], line, is.start + index, separator, &mut found);
            left = twin + 1;
        }
        add_gone(&gone[left..], is.end, &mut found);
        add_new(&alone, new, &mut found);
    }
    for it in &mut found {
        it.cells = separator;
        if it.new.is_empty() {
            let text = |at: Option<usize>| Some(new.get(at?)?.text.clone());
            it.around = [text(it.at.checked_sub(1)), text(Some(it.at))];
        }
    }
    found.sort_by_key(|it| (it.at, it.part, !it.new.is_empty()));
    found
}

/// The first of the old lines that this one was.
fn twin_of(line: &Line, gone: &[Line], separator: Option<char>) -> Option<usize> {
    if is_empty(line) {
        return None;
    }
    gone.iter().take(MOST_PAIRED).position(|old| match separator {
        Some(sign) => {
            let (old, new) = (cells_of(&old.text, sign), cells_of(&line.text, sign));
            let same = old.iter().zip(&new).filter(|(a, b)| a == b && !a.is_empty()).count();
            let filled = old.iter().filter(|cell| !cell.is_empty()).count();
            filled > 0 && same * 2 >= filled
        }
        None => !is_empty(old) && are_alike(&old.text, &line.text),
    })
}

fn is_empty(line: &Line) -> bool {
    line.text.trim().is_empty()
}

fn add_gone(gone: &[Line], at: usize, found: &mut Vec<LineDifference>) {
    if gone.iter().all(is_empty) {
        return;
    }
    let kind = MarkKind::Gone { old: text_of(gone).trim().into() };
    found.push(LineDifference {
        kind,
        at,
        new: Vec::new(),
        old: gone.to_vec(),
        part: None,
        cells: None,
        around: [None, None],
    });
}

fn add_changed(
    old: &Line,
    new: &Line,
    at: usize,
    separator: Option<char>,
    found: &mut Vec<LineDifference>,
) {
    let mut add = |kind, part| {
        let (new, old) = (vec![new.clone()], vec![old.clone()]);
        found.push(LineDifference { kind, at, new, old, part, cells: None, around: [None, None] });
    };
    if let Some(sign) = separator.filter(|_| new.kind != LineKind::Sheet) {
        let (old, new) = (cells_of(&old.text, sign), cells_of(&new.text, sign));
        let cell = |cells: &[String], at: usize| cells.get(at).cloned().unwrap_or_default();
        for column in 0..old.len().max(new.len()) {
            let (old, new) = (cell(&old, column), cell(&new, column));
            if old != new {
                add(cell_kind(&old, &new), Some((column, column + 1)));
            }
        }
        return;
    }
    let Some(pieces) = pieces(&old.text, &new.text) else {
        return add(MarkKind::Changed { old: old.text.clone() }, None);
    };
    for piece in pieces {
        let kind = match (piece.old, piece.part.0 == piece.part.1) {
            (old, true) => MarkKind::Gone { old },
            (old, false) if old.is_empty() => MarkKind::New,
            (old, false) => MarkKind::Changed { old },
        };
        add(kind, Some(piece.part));
    }
}

fn add_new(alone: &[usize], lines: &[Line], found: &mut Vec<LineDifference>) {
    let mut blocks: Vec<Range<usize>> = Vec::new();
    for at in alone.iter().copied().filter(|at| !is_empty(&lines[*at])) {
        let last = blocks.last_mut().filter(|it| it.end == at && alone.len() > MOST_ALONE);
        match last {
            Some(last) => last.end = at + 1,
            None => blocks.push(at..at + 1),
        }
    }
    found.extend(blocks.into_iter().map(|block| LineDifference {
        kind: MarkKind::New,
        at: block.start,
        new: lines[block].to_vec(),
        old: Vec::new(),
        part: None,
        cells: None,
        around: [None, None],
    }));
}

#[cfg(test)]
mod tests {
    use os_core::document::lines_of;

    use super::*;

    type Told = (usize, MarkKind, Option<(usize, usize)>);

    fn told(path: &str, old: &str, new: &str) -> Vec<Told> {
        let found = line_differences(path, &lines_of(old), &lines_of(new));
        found.into_iter().map(|it| (it.at, it.kind, it.part)).collect()
    }

    #[test]
    fn words_that_are_gone_are_marked_where_they_were() {
        let old = "# Fitting\n\nThree days in March (with a break). 1,900 euros.\n\nBen comes.\n";
        let new = "# Fitting\n\nThree days in March (with a break).\n";
        let gone = |old: &str| MarkKind::Gone { old: old.into() };
        assert_eq!(
            told("a.md", old, new),
            [(2, gone("1,900 euros."), Some((35, 35))), (3, gone("Ben comes."), None)]
        );
    }

    #[test]
    fn a_table_has_marks_on_cells_and_on_new_rows() {
        let old = "Date,Name,Total\n2026-11-04,Luna,214.60\n";
        let new = "Date,Name,Total\n2026-11-04,Luna,241.60\n2026-12-14,Pino,129.95\n";
        let changed = MarkKind::Changed { old: "214.60".into() };
        assert_eq!(told("a.csv", old, new), [(1, changed, Some((2, 3))), (2, MarkKind::New, None)]);
    }

    #[test]
    fn many_new_lines_are_one_mark() {
        let new: Vec<String> = (0..100).map(|at| format!("Line {at}")).collect();
        let found = line_differences("a.txt", &lines_of(""), &lines_of(&new.join("\n")));
        assert_eq!((found.len(), found[0].new.len()), (1, 100));
    }
}

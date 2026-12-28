//! Columns that come and go in the tables of a page. Every row has the letters of its cells, so a column that comes or
//! goes changes all rows of its table. The rows of a file know which column of it each cell is, see
//! [`CellLook::Origin`].

use std::ops::Range;

use super::cells::CELL;
use super::looks::{self, CellLook, CellMark, origin_of, set_look};
use super::{Block, Line, LineKind, Selection, Spot};

/// More cells than this beside each other are no table for a page.
pub(super) const MOST_COLUMNS: usize = 60;

/// Why a table on a page has to stay as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stuck {
    /// Some cells are one, so nobody can say where a column is.
    Merged,
    TooMany,
}

impl Line {
    pub fn cell_count(&self) -> usize {
        self.text.matches(CELL).count() + 1
    }

    /// Which cell of a row a letter is in.
    pub fn cell_of(&self, letter: usize) -> usize {
        self.text.chars().take(letter).filter(|it| *it == CELL).count()
    }

    /// The first letter of a cell of a row, or one more than the last one of the row.
    pub fn start_of_cell(&self, cell: usize) -> usize {
        let mut signs = self.text.chars().enumerate().filter(|(_, it)| *it == CELL);
        match cell.checked_sub(1) {
            None => 0,
            Some(before) => signs.nth(before).map_or(self.letters() + 1, |(at, _)| at + 1),
        }
    }

    /// This row with empty cells before one of its cells. They look like the one before them, or like the first one.
    fn with_cells(&self, at: usize, count: usize) -> Line {
        let signs = CELL.to_string().repeat(count);
        let (mut row, rest) = self.split_at(self.start_of_cell(at));
        row.text.push_str(&signs);
        row.append(rest);
        let mut cells = self.cells.clone();
        looks::insert_cells(&mut cells, at, count);
        if at == 0 {
            let first = cells.iter().filter(|mark| mark.has(count)).map(|mark| mark.look.clone());
            let first: Vec<_> = first.filter(|it| !matches!(it, CellLook::Origin(_))).collect();
            first.iter().for_each(|look| set_look(&mut cells, 0..count, look, true));
        }
        Line { cells, origin: self.origin, ..row }
    }

    /// This row without some of its cells. At least one has to stay.
    fn without_cells(&self, gone: &Range<usize>) -> Line {
        let is_last = gone.end >= self.cell_count();
        // The sign before the last cells goes with them.
        let start = self.start_of_cell(gone.start) - usize::from(is_last);
        let (mut row, _) = self.split_at(start);
        if !is_last {
            row.append(self.split_at(self.start_of_cell(gone.end)).1);
        }
        let mut cells = self.cells.clone();
        looks::remove_cells(&mut cells, gone.clone());
        Line { cells, origin: self.origin, ..row }
    }

    /// Whether the other one is the same but for what only its file decides about the cells of a row: how wide they are,
    /// and which columns they were.
    pub(super) fn is_same_row_as(&self, other: &Line) -> bool {
        let is_own = |mark: &&CellMark| {
            self.kind != LineKind::Row
                || !matches!(mark.look, CellLook::Width(_) | CellLook::Origin(_))
        };
        let (own, others) = (self.cells.iter().filter(is_own), other.cells.iter().filter(is_own));
        own.eq(others)
            && *self == Line { cells: self.cells.clone(), origin: self.origin, ..other.clone() }
    }
}

/// The rows of the table around a line of a page.
pub fn table_around(lines: &[Line], line: usize) -> Option<Range<usize>> {
    let is_row = |line: &&Line| line.kind == LineKind::Row;
    lines.get(line).filter(is_row)?;
    let above = lines[..line].iter().rev().take_while(is_row).count();
    let below = lines[line..].iter().take_while(is_row).count();
    Some(line - above..line + below)
}

/// What is selected in the table around the caret: rows and cells, both from 0.
pub fn cells_selected(lines: &[Line], selection: Selection) -> Option<(Range<usize>, Block)> {
    let rows = table_around(lines, selection.to.line)?;
    let cell =
        |at: Spot| Spot { line: at.line - rows.start, letter: lines[at.line].cell_of(at.letter) };
    let to = cell(selection.to);
    let from = if rows.contains(&selection.from.line) { cell(selection.from) } else { to };
    let block = Selection { from, to }.block();
    Some((rows, block))
}

/// The rows of a table with new columns before the column `at`.
pub fn insert_columns(rows: &[Line], at: usize, count: usize) -> Result<Vec<Line>, Stuck> {
    let columns = columns_in(rows)?;
    if columns + count > MOST_COLUMNS || at > columns {
        return Err(Stuck::TooMany);
    }
    Ok(rows.iter().map(|row| row.with_cells(at, count)).collect())
}

/// The rows of a table without some columns. When none is left, there are no rows either.
pub fn remove_columns(rows: &[Line], gone: Range<usize>) -> Result<Vec<Line>, Stuck> {
    let columns = columns_in(rows)?;
    let gone = gone.start.min(columns)..gone.end.min(columns);
    Ok(match gone.len() {
        0 => rows.to_vec(),
        all if all == columns => Vec::new(),
        _ => rows.iter().map(|row| row.without_cells(&gone)).collect(),
    })
}

/// How many columns a table has. A row of a file that doesn't know its columns is in a table with merged cells.
fn columns_in(rows: &[Line]) -> Result<usize, Stuck> {
    let count = rows.first().map_or(0, Line::cell_count);
    let is_plain =
        |row: &Line| row.cell_count() == count && (row.origin.is_none() || knows_its_columns(row));
    if rows.iter().all(is_plain) { Ok(count) } else { Err(Stuck::Merged) }
}

pub(super) fn knows_its_columns(row: &Line) -> bool {
    row.cells.iter().any(|mark| matches!(mark.look, CellLook::Origin(_)))
}

/// A row that somebody wrote anew, and the row that it was before.
pub(super) struct Rewritten<'l> {
    pub was: &'l Line,
    pub now: &'l mut Line,
}

/// Gives rows with other cells than before the looks of those that are still there. Their words say which ones those
/// are, and all rows have to agree, because one alone can have the same words twice.
pub(super) fn follow_columns(mut rows: Vec<Rewritten>) {
    rows.retain(|row| knows_its_columns(row.was));
    while let Some(first) = rows.first() {
        let (old, new) = (first.was.cell_count(), first.now.cell_count());
        let is_alike = |row: &Rewritten| (row.was.cell_count(), row.now.cell_count()) == (old, new);
        let (mut alike, others) = rows.into_iter().partition::<Vec<_>, _>(is_alike);
        rows = others;
        if old == new {
            continue;
        }
        let at = place_of_change(&alike);
        for Rewritten { was, now } in &mut alike {
            now.cells.clone_from(&was.cells);
            if new > old {
                looks::insert_cells(&mut now.cells, at, new - old);
            } else {
                looks::remove_cells(&mut now.cells, at..at + old - new);
            }
        }
    }
}

/// Where cells came or went: where the most words are still the same. The last such place, because most new columns
/// are at the end.
fn place_of_change(rows: &[Rewritten]) -> usize {
    let mut same: Vec<usize> = Vec::new();
    for Rewritten { was, now } in rows {
        let (was, now): (Vec<&str>, Vec<&str>) =
            (was.text.split(CELL).collect(), now.text.split(CELL).collect());
        let (few, many) = if was.len() < now.len() { (was, now) } else { (now, was) };
        let more = many.len() - few.len();
        same.resize(few.len() + 1, 0);
        for (at, same) in same.iter_mut().enumerate() {
            let is_same = |(cell, text): &(usize, &&str)| {
                **text == many[if *cell < at { *cell } else { cell + more }]
            };
            *same += few.iter().enumerate().filter(is_same).count();
        }
    }
    (0..same.len()).max_by_key(|at| same[*at]).unwrap_or(0)
}

/// The looks of a row from an older state of its file, for the file as it is now. `before` is the row that it takes the
/// place of as it was then, and `here` the same one now. So a column finds its place again also after the file was saved.
pub(super) fn moved_columns(
    cells: &[CellMark],
    before: &Line,
    here: &Line,
    count: usize,
) -> Vec<CellMark> {
    let mut moved: Vec<CellMark> = cells.to_vec();
    moved.retain(|mark| !matches!(mark.look, CellLook::Origin(_)));
    for column in 0..count {
        let origin = origin_of(cells, column);
        let is_it = |at: &usize| origin.is_some() && origin_of(&before.cells, *at) == origin;
        let now = (0..before.cell_count()).find(is_it).and_then(|at| origin_of(&here.cells, at));
        if let Some(now) = now {
            moved.push(CellMark { from: column, to: column + 1, look: CellLook::Origin(now) });
        }
    }
    join_origins(&mut moved);
    moved
}

/// Columns that are side by side in the file are one mark.
pub fn join_origins(marks: &mut Vec<CellMark>) {
    let is_origin = |mark: &CellMark| matches!(mark.look, CellLook::Origin(_));
    let (mut origins, others): (Vec<_>, Vec<_>) = marks.drain(..).partition(is_origin);
    origins.sort_by_key(|mark| mark.from);
    origins.dedup_by(|next, last| {
        let joins = last.to == next.from
            && origin_of(std::slice::from_ref(last), last.from)
                .zip(origin_of(std::slice::from_ref(next), next.from))
                .is_some_and(|(first, second)| first + last.to - last.from == second);
        if joins {
            last.to = next.to;
        }
        joins
    });
    *marks = others;
    marks.extend(origins);
    looks::tidy(marks);
}

#[cfg(test)]
mod tests {
    use super::super::{Mark, MarkLook, Step, text_of};
    use super::*;

    fn mark(from: usize, to: usize, look: CellLook) -> CellMark {
        CellMark { from, to, look }
    }

    /// A row of a file, with a width for each cell.
    fn row(text: &str) -> Line {
        let mut row = Line { kind: LineKind::Row, ..Line::from(&*text.replace('|', "\u{1f}")) };
        let count = row.cell_count();
        row.cells =
            (0..count).map(|at| mark(at, at + 1, CellLook::Width(10 + at as u32))).collect();
        row.cells.push(mark(0, count, CellLook::Origin(0)));
        row.origin = Some(7);
        looks::tidy(&mut row.cells);
        row
    }

    fn origins(row: &Line) -> Vec<Option<usize>> {
        (0..row.cell_count()).map(|column| origin_of(&row.cells, column)).collect()
    }

    fn text(rows: &[Line]) -> String {
        text_of(rows).replace(CELL, "|")
    }

    #[test]
    fn a_column_comes_with_its_looks_and_goes_again() {
        let bold = Mark { from: 3, to: 5, look: MarkLook::Bold };
        let rows = [Line { marks: vec![bold], ..row("ab|cd|e") }, row("||")];
        let new = insert_columns(&rows, 1, 1).unwrap();
        assert_eq!((text(&new).as_str(), new[0].origin), ("ab||cd|e\n|||", Some(7)));
        assert_eq!(new[0].marks, [Mark { from: 4, to: 6, ..bold }]);
        assert_eq!(origins(&new[1]), [Some(0), None, Some(1), Some(2)]);
        let width = |look: u32| CellLook::Width(look);
        assert!(new[0].cells.contains(&mark(0, 2, width(10))), "{:?}", new[0].cells);
        assert_eq!(remove_columns(&new, 1..2).unwrap()[0].text, rows[0].text);

        let first = insert_columns(&rows, 0, 2).unwrap();
        assert_eq!(text(&first), "||ab|cd|e\n||||");
        assert!(first[0].cells.contains(&mark(0, 3, width(10))));
        assert_eq!(text(&insert_columns(&rows, 3, 1).unwrap()), "ab|cd|e|\n|||");
        assert_eq!(text(&remove_columns(&rows, 1..3).unwrap()), "ab\n");
        assert_eq!(text(&remove_columns(&rows, 0..1).unwrap()), "cd|e\n|");
        assert_eq!(remove_columns(&rows, 0..9).unwrap(), []);
    }

    #[test]
    fn a_table_with_merged_cells_stays_as_it_is() {
        assert_eq!(insert_columns(&[row("a|b"), row("c")], 0, 1), Err(Stuck::Merged));
        let merged = Line { cells: Vec::new(), ..row("a|b") };
        assert_eq!(remove_columns(std::slice::from_ref(&merged), 0..1), Err(Stuck::Merged));
        let new = Line { origin: None, ..merged };
        assert!(insert_columns(&[new], 2, MOST_COLUMNS - 2).is_ok());
        assert_eq!(insert_columns(&[row("a|b")], 2, MOST_COLUMNS), Err(Stuck::TooMany));
    }

    #[test]
    fn what_is_selected_has_a_name() {
        let lines = ["x".into(), row("ab|c"), row("d|e")];
        let at = |line, letter| Spot { line, letter };
        let name = |from, to| {
            cells_selected(&lines, Selection { from, to }).map(|(_, block)| block.name())
        };
        assert_eq!(name(at(1, 2), at(1, 2)).as_deref(), Some("A1"));
        assert_eq!(name(at(1, 3), at(2, 0)).as_deref(), Some("A1:B2"));
        assert_eq!(name(at(0, 0), at(2, 2)).as_deref(), Some("B2"));
        assert_eq!(name(at(1, 0), at(0, 0)), None);
    }

    #[test]
    fn whoever_writes_all_rows_anew_adds_a_column() {
        let lines = vec![row("Name|"), row("Ana|"), row("|")];
        let bare = |text: &[&str]| -> Vec<Line> { text.iter().map(|it| Line::from(*it)).collect() };
        let after = |new: &[&str]| {
            let old = bare(&["Name\t", "Ana\t", "\t"]);
            let mut lines = lines.clone();
            let step = Step::Lines { at: 0, old, new: bare(new) }.filled_in(&lines);
            step.apply(&mut lines).unwrap();
            lines
        };
        let new = after(&["Name\tAge\t", "Ana\t7\t", "\t\t"]);
        assert_eq!(text(&new), "Name|Age|\nAna|7|\n||");
        assert!(new.iter().all(|row| origins(row) == [Some(0), None, Some(1)]), "{new:?}");
        let new = after(&["Name", "Ana", ""]);
        assert!(new.iter().all(|row| origins(row) == [Some(0)] && row.origin == Some(7)));
    }

    #[test]
    fn undo_works_also_after_the_file_was_read_again() {
        let old = vec![row("a|b"), row("c|d")];
        let new = insert_columns(&old, 1, 1).unwrap();
        let step = Step::Lines { at: 0, old: old.clone(), new };
        // The file that was saved then has three columns of its own, and other widths.
        let mut now = vec![row("a||b"), row("c||d")];
        let forgotten = |step: Step| {
            let Step::Lines { at, mut old, mut new } = step;
            old.iter_mut().chain(&mut new).for_each(|line| line.origin = None);
            Step::Lines { at, old, new }
        };
        let back = forgotten(step.turned()).filled_in(&now);
        back.apply(&mut now).unwrap();
        assert_eq!((text(&now).as_str(), origins(&now[1])), ("a|b\nc|d", vec![Some(0), Some(2)]));
        assert_eq!(now[1].origin, Some(7));
        let mut now = old;
        forgotten(step).filled_in(&now).apply(&mut now).unwrap();
        assert_eq!(origins(&now[0]), [Some(0), None, Some(1)]);
    }
}

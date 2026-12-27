//! Writes the lines of a document back into the Excel file that they came from. It finds the steps that lead from the
//! file to the lines, does them in place, and reads the new file again. Only when that gives the same lines, it is
//! right. So whatever goes wrong here, nobody's file gets worse without a word.

use std::collections::BTreeMap;
use std::ops::Range;

use os_core::document::cells::{CELL, cells_of};
use os_core::document::content::meaning;
use os_core::document::looks::{CellLook, CellMark, CellStyle, MOST_COLUMNS, origin_of, style_of};
use os_core::document::{column_name, sheets};
use os_core::{Line, OsError, tr, tr_with};
use os_xlsx::{Area, Axis, Calculator, Content, Place, Shift, Step, blank, open, save};

use super::cells::content_of;
use super::reading::{in_words, lines_of, look_of};

/// A sheet in the lines of a document.
struct Sheet<'l> {
    title: &'l Line,
    rows: &'l [Line],
}

/// What a cell has, and what it looks like.
type Cell = (Content, CellStyle);

/// Without an original it begins with a new file, and without lines that is all.
pub fn write(original: &[u8], lines: &[Line], calculator: Calculator) -> Result<Vec<u8>, OsError> {
    if original.is_empty() {
        let new = blank(&format!("{}1", tr("Sheet"))).map_err(in_words)?;
        return if lines.is_empty() { Ok(new) } else { write(&new, lines, calculator) };
    }
    let old = read(original)?;
    let (was, now) = (sheets_of(&old), sheets_of(lines));
    let mut steps = shape_steps(&was, &now)?;
    let changes = match steps.is_empty() {
        true => cell_steps(&was, &now),
        // The cells are compared with where they are after the rows and columns have moved.
        false => {
            let moved = save(original, &steps, Calculator::Excel).map_err(in_words)?;
            cell_steps(&sheets_of(&read(&moved.bytes)?), &now)
        }
    };
    steps.extend(changes);
    if steps.is_empty() {
        return Ok(original.to_vec());
    }
    let saved = save(original, &steps, calculator).map_err(in_words)?;
    let new = read(&saved.bytes)?;
    match difference(&sheets_of(&new), &now) {
        None => Ok(saved.bytes),
        Some(place) => Err(OsError::File(tr_with(
            "this change can't be saved without a loss, at {place}",
            &[("place", &place)],
        ))),
    }
}

fn read(bytes: &[u8]) -> Result<Vec<Line>, OsError> {
    lines_of(&open(bytes).map_err(in_words)?)
}

fn sheets_of(lines: &[Line]) -> Vec<Sheet<'_>> {
    let sheets = sheets::sheets_of(lines).into_iter();
    let sheet =
        |it: sheets::Sheet| Some(Sheet { title: lines.get(it.title?)?, rows: &lines[it.rows] });
    sheets.filter_map(sheet).collect()
}

/// The steps for rows, columns and sheets that came or went.
fn shape_steps(was: &[Sheet], now: &[Sheet]) -> Result<Vec<Step>, OsError> {
    let mut steps = Vec::new();
    // Some can be gone. New sheets are the last ones, and all others keep their order.
    let mut kept = now.iter().peekable();
    let mut pairs = Vec::new();
    for old in was {
        match kept.next_if(|new| new.title.origin == old.title.origin) {
            Some(new) => pairs.push((old, new)),
            None => steps.push(Step::RemoveSheet { name: old.title.text.clone() }),
        }
    }
    let new: Vec<&Sheet> = kept.collect();
    if new.iter().any(|new| new.title.origin.is_some()) {
        return Err(OsError::File(tr("a sheet can't be moved yet").into()));
    }
    for (old, new) in &pairs {
        let sheet = &old.title.text;
        let rows = new.rows.iter().map(|row| row.origin.map(|row| row as usize)).collect();
        let columns = (0..MOST_COLUMNS).map(|it| origin_of(&new.title.cells, it)).collect();
        for (axis, origins, count) in
            [(Axis::Rows, rows, old.rows.len()), (Axis::Columns, columns, MOST_COLUMNS)]
        {
            let shifts = shifts(axis, origins, count).into_iter();
            steps.extend(shifts.map(|shift| Step::Shift { sheet: sheet.clone(), shift }));
        }
    }
    for (old, new) in pairs.iter().filter(|(old, new)| old.title.text != new.title.text) {
        let (from, to) = (old.title.text.clone(), new.title.text.clone());
        steps.push(Step::RenameSheet { from, to });
    }
    steps.extend(new.iter().map(|sheet| Step::AddSheet { name: sheet.title.text.clone() }));
    Ok(steps)
}

/// The steps from the numbers 0 to `count` to these ones, where `None` is a new row or column.
fn shifts(axis: Axis, mut origins: Vec<Option<usize>>, count: usize) -> Vec<Shift> {
    // A second one with the same number is new, and so is one that is in the wrong order.
    let mut next = 0;
    for origin in &mut origins {
        *origin = origin.filter(|origin| *origin >= next && *origin < count);
        next = origin.map_or(next, |origin| origin + 1);
    }
    let last = origins.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
    origins.truncate(last);
    // Pushing cells to the right leaves no room for the last columns, and that is no reason to remove them.
    let end = if axis == Axis::Columns { next } else { count };
    let mut is_kept = vec![false; end];
    origins.iter().flatten().for_each(|origin| is_kept[*origin] = true);
    let shift = |range: &Range<usize>, removes| Shift {
        axis,
        at: range.start as u32,
        count: range.len() as u32,
        removes,
    };
    let gone = runs(is_kept.iter().map(|is_kept| !is_kept));
    let new = runs(origins.iter().map(Option::is_none));
    // From the end, so that the numbers of the others stay the same. New ones come from the start.
    let gone = gone.iter().rev().map(|range| shift(range, true));
    gone.chain(new.iter().map(|range| shift(range, false))).collect()
}

/// The ranges in which something is the case.
fn runs(are: impl Iterator<Item = bool>) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (at, _) in are.enumerate().filter(|(_, is)| *is) {
        match runs.last_mut().filter(|run| run.end == at) {
            Some(run) => run.end += 1,
            None => runs.push(at..at + 1),
        }
    }
    runs
}

/// The steps for everything in the cells, in sheets that have the same shape by now.
fn cell_steps(was: &[Sheet], now: &[Sheet]) -> Vec<Step> {
    let mut steps = Vec::new();
    for (old, new) in was.iter().zip(now) {
        let sheet = || new.title.text.clone();
        let (before, after) = (merged_in(old), merged_in(new));
        let gone = before.iter().filter(|area| !after.contains(area));
        steps.extend(gone.map(|area| Step::Unmerge { sheet: sheet(), area: *area }));
        for (at, (was, is)) in changed_cells(old, new) {
            // Its look comes first: a day in a cell without a format would only be a number.
            if was.1 != is.1 {
                steps.push(Step::Look { sheet: sheet(), at, look: look_of(&is.1) });
            }
            if was.0 != is.0 {
                steps.push(Step::Set { sheet: sheet(), at, content: is.0 });
            }
        }
        for (first, last, width) in new_widths(&old.title.cells, &new.title.cells) {
            steps.push(Step::Width { sheet: sheet(), first, last, width });
        }
        let added = after.iter().filter(|area| !before.contains(area));
        steps.extend(added.map(|area| Step::Merge { sheet: sheet(), area: *area }));
    }
    steps
}

/// The first place where two files are different, as people call it.
fn difference(one: &[Sheet], other: &[Sheet]) -> Option<String> {
    let titles = |sheets: &[Sheet]| -> Vec<String> {
        sheets.iter().map(|sheet| sheet.title.text.clone()).collect()
    };
    if titles(one) != titles(other) {
        return Some(tr("the names of the sheets").into());
    }
    one.iter().zip(other).find_map(|(one, other)| {
        let sheet = &one.title.text;
        let rows = one.rows.len().min(other.rows.len()) as u32;
        let lost = changed_cells(one, other).into_iter().find(|(at, (was, is))| {
            // A new cell looks like its column. Of the rows after the last words, not all are read. And nobody sees
            // the color of no words.
            let ink = if was.0 == Content::Empty { is.1.ink } else { was.1.ink };
            let looks_right = CellStyle { ink, ..was.1.clone() } == is.1
                || is.1 == CellStyle::default()
                || at.row >= rows;
            !looks_right || !is_same_content(&was.0, &is.0)
        });
        if let Some((at, _)) = lost {
            return Some(format!("{sheet}!{at}"));
        }
        let (before, after) = (merged_in(one), merged_in(other));
        let area = before.iter().find(|area| !after.contains(area));
        let area = area.or_else(|| after.iter().find(|area| !before.contains(area)));
        let widths = new_widths(&one.title.cells, &other.title.cells);
        let width = widths.first().map(|(first, ..)| column_name(*first as usize));
        area.map(|area| area.to_string()).or(width).map(|place| format!("{sheet}!{place}"))
    })
}

/// The cells that have something else, or look different.
fn changed_cells(was: &Sheet, now: &Sheet) -> BTreeMap<Place, (Cell, Cell)> {
    let mut changed = BTreeMap::new();
    let nothing = Line::default();
    let covered = merged_in(now);
    for row in 0..was.rows.len().max(now.rows.len()) {
        let old = was.rows.get(row).unwrap_or(&nothing);
        let new = now.rows.get(row).unwrap_or(&nothing);
        if old.text == new.text && old.cells == new.cells {
            continue;
        }
        let (old, new) = (Row::of(old), Row::of(new));
        for column in 0..old.width().max(new.width()) {
            let at = Place::new(row as u32, column as u32);
            let (was, mut is) = (old.cell(column), new.cell(column));
            // Nobody sees the look of a cell that is below another one, or of one after the end.
            if row >= now.rows.len() || covered.iter().any(|area| area.has(at) && area.first != at)
            {
                is.1.clone_from(&was.1);
            }
            if was != is {
                changed.insert(at, (was, is));
            }
        }
    }
    changed
}

struct Row<'l> {
    cells: Vec<String>,
    marks: &'l [CellMark],
}

impl<'l> Row<'l> {
    fn of(line: &'l Line) -> Self {
        Row { cells: cells_of(&line.text, CELL), marks: &line.cells }
    }

    fn width(&self) -> usize {
        let marks = self.marks.iter().map(|mark| mark.to).max().unwrap_or(0);
        self.cells.len().max(marks).min(MOST_COLUMNS)
    }

    fn cell(&self, column: usize) -> Cell {
        let words = self.cells.get(column).map_or("", String::as_str);
        let (content, asked) = meaning(words, false);
        let mut style = style_of(self.marks, column);
        // Whoever types `5%` or a day wants to see it like that.
        style.format = style.format.or(asked);
        (content_of(content), style)
    }
}

/// The file can have a formula with other spaces, larger letters or more quotes, and it means the same.
fn is_same_content(one: &Content, other: &Content) -> bool {
    let plain = |formula: &str| -> String {
        let signs = formula.chars().filter(|sign| !sign.is_whitespace() && *sign != '\'');
        signs.flat_map(char::to_uppercase).collect()
    };
    match (one, other) {
        (Content::Formula(one), Content::Formula(other)) => {
            one == other || plain(one) == plain(other)
        }
        _ => one == other,
    }
}

fn merged_in(sheet: &Sheet) -> Vec<Area> {
    let mut areas = Vec::new();
    for (row, line) in (0..).zip(sheet.rows) {
        for mark in &line.cells {
            if let CellLook::Merged(rows) = mark.look {
                let first = Place::new(row, mark.from as u32);
                let last = Place::new(row + rows.max(1) as u32 - 1, mark.to as u32 - 1);
                areas.push(Area::new(first, last));
            }
        }
    }
    areas
}

/// The columns with another width, from the first to the last one, and how wide they are.
fn new_widths(was: &[CellMark], now: &[CellMark]) -> Vec<(u32, u32, f64)> {
    let width = |marks: &[CellMark], column: usize| {
        marks.iter().filter(|mark| mark.has(column)).find_map(|mark| match mark.look {
            CellLook::Width(width) => Some(width),
            _ => None,
        })
    };
    let mut changed: Vec<(u32, u32, f64)> = Vec::new();
    for column in 0..MOST_COLUMNS {
        let Some(new) = width(now, column).filter(|new| Some(*new) != width(was, column)) else {
            continue;
        };
        let (column, new) = (column as u32, f64::from(new));
        match changed.last_mut().filter(|(_, last, width)| last + 1 == column && *width == new) {
            Some((_, last, _)) => *last = column,
            None => changed.push((column, column, new)),
        }
    }
    changed
}

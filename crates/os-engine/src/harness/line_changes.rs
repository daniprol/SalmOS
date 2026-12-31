//! The changes of lines that a model wants, as steps for a document. Each says which text it is about, so none gets
//! into the wrong line, and one that doesn't fit spoils all: a job that is half done looks as if it was complete.

use std::ops::RangeInclusive;

use os_core::document::cells::{cells_of, separator_of};
use os_core::{Command, Line, LineChange, LineKind, Selection, Step};

use super::edits::edit_all;
use crate::documents::is_table;

/// The only part of a file that somebody wants changed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Area {
    /// From 0.
    pub lines: RangeInclusive<usize>,
    /// Of a table, from 0.
    pub columns: Option<RangeInclusive<usize>>,
}

impl Area {
    pub fn of(selection: Selection, path: &str) -> Self {
        let block = selection.block();
        let columns = is_table(path).then_some(block.left..=block.right);
        Area { lines: block.top..=block.bottom, columns }
    }
}

/// The command that makes all of them at once. `lines` is the whole document.
pub(super) fn command_for(
    path: String,
    lines: &[Line],
    changes: &[LineChange],
    area: Option<&Area>,
) -> Result<Command, String> {
    let words: Vec<String> = lines.iter().map(Line::in_words).collect();
    let mut steps: Vec<(usize, Step)> = Vec::new();
    let mut added: Vec<String> = Vec::new();
    for change in changes {
        let new = change.new.iter().flat_map(|text| text.split('\n')).map(String::from);
        if change.line == 0 {
            added.extend(new);
            continue;
        }
        let at = place_of(change, &words)?;
        if steps.iter().any(|(known, _)| *known == at) {
            return Err(format!("line {} is there twice", change.line));
        }
        let new: Vec<String> = new.collect();
        if new == [words[at].clone()] {
            continue;
        }
        check_area(area, at, &words, &new)?;
        check_cells(&path, lines, &words, at, &new)?;
        steps.push((at, step(at, &words[at..=at], &new)));
    }
    // From the end to the start, so that no step moves the lines of another.
    steps.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut steps: Vec<Step> = steps.into_iter().map(|(_, step)| step).collect();
    if !added.is_empty() {
        steps.insert(0, at_the_end(&path, lines, &words, added, area)?);
    }
    if steps.is_empty() { Err("nothing would change".into()) } else { Ok(edit_all(path, steps)) }
}

/// The new lines come after the last one that has something in it.
fn at_the_end(
    path: &str,
    lines: &[Line],
    words: &[String],
    mut added: Vec<String>,
    area: Option<&Area>,
) -> Result<Step, String> {
    let end = words.iter().rposition(|line| !line.trim().is_empty()).map_or(0, |last| last + 1);
    if area.is_some_and(|area| *area.lines.end() < end + added.len() - 1) {
        return Err("the new lines are not in the area".into());
    }
    if let (true, Some(first)) = (is_table(path), words.first().filter(|_| end > 0)) {
        let separator = separator_of(first);
        let wanted = cells_of(first, separator).len();
        for row in &mut added {
            // Whoever leaves out the empty cells at the end means the same.
            while cells_of(row, separator).len() < wanted {
                row.push(separator);
            }
        }
    }
    let Some(last) = end.checked_sub(1) else { return Ok(step(0, &[], &added)) };
    check_cells(path, lines, words, last, &added)?;
    if lines[last].kind != LineKind::Row {
        return Ok(step(end, &[], &added));
    }
    // With the row before them, they become rows of the same table.
    added.insert(0, words[last].clone());
    Ok(step(last, &words[last..end], &added))
}

fn step(at: usize, old: &[String], new: &[String]) -> Step {
    let lines = |texts: &[String]| texts.iter().map(|text| Line::from(&**text)).collect();
    Step::Lines { at, old: lines(old), new: lines(new) }
}

/// The line that a change means, also when somebody else put others above it by now.
fn place_of(change: &LineChange, words: &[String]) -> Result<usize, String> {
    let is_it = |line: &String| line.trim_end() == change.old.trim_end();
    if words.get(change.line - 1).is_some_and(is_it) {
        return Ok(change.line - 1);
    }
    let mut same = words.iter().enumerate().filter(|(_, line)| is_it(line));
    match (same.next(), same.next()) {
        (Some((at, _)), None) if !change.old.trim().is_empty() => Ok(at),
        _ => Err(format!("line {} is not `{}`", change.line, change.old)),
    }
}

fn check_area(
    area: Option<&Area>,
    at: usize,
    words: &[String],
    new: &[String],
) -> Result<(), String> {
    let Some(area) = area else { return Ok(()) };
    let is_fine = match &area.columns {
        _ if !area.lines.contains(&at) => false,
        None => true,
        Some(columns) => {
            let separator = separator_of(&words[0]);
            let cells = |row: &str| cells_of(row, separator);
            let old = cells(&words[at]);
            let others = |cells: Vec<String>| -> Vec<String> {
                let outside = cells.into_iter().enumerate().filter(|(at, _)| !columns.contains(at));
                outside.map(|(_, cell)| cell).collect()
            };
            new.len() == 1 && others(cells(&new[0])) == others(old)
        }
    };
    if is_fine { Ok(()) } else { Err(format!("line {} is not in the area", at + 1)) }
}

/// A row keeps its number of cells. The line `at` is the row that they take the place of, or the one before them.
fn check_cells(
    path: &str,
    lines: &[Line],
    words: &[String],
    at: usize,
    new: &[String],
) -> Result<(), String> {
    let separator = match lines[at].kind {
        LineKind::Row => '\t',
        _ if is_table(path) => separator_of(&words[0]),
        _ => return Ok(()),
    };
    let count = |row: &str| cells_of(row, separator).len();
    // A text in quotes can go on over several lines, and then nobody can count the cells of one.
    if lines[at].kind != LineKind::Row && count(&words[at]) != count(&words[0]) {
        return Ok(());
    }
    match new.iter().find(|row| count(row) != count(&words[at])) {
        Some(row) => Err(format!("a row has {} cells, and `{row}` has others", count(&words[at]))),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/line_changes.rs"]
mod tests;

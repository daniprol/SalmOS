//! Finding words in the cells of a table, and putting others in their place. A cell is found by what somebody typed in
//! it and by what it shows, in all sheets that aren't hidden.

use os_core::document::cells::{cells_of, rows_of, with_cell};
use os_core::document::results::{ShownCell, shown_in};
use os_core::document::sheets::{Sheet, sheets_of};
use os_core::document::{Block, Replace, Words, text_of};
use os_core::{Line, Mark, MarkLook, OsError, Seen, Selection, Spot, Step, tr_with};

use super::changes::Work;
use super::is_hidden;
use super::reading::{Table, sheet_in};

/// Where words are in the cells of a document, seen from one of them.
#[derive(Debug, PartialEq)]
pub struct CellPlaces {
    pub total: usize,
    /// The next one: its number from 0, the name of its sheet, and where it is there.
    pub next: Option<(usize, String, Spot)>,
}

/// The next cell with these words after the selected ones of the sheet `home`, or the last one before them.
pub fn places_in(
    lines: &[Line],
    results: &[Vec<ShownCell>],
    words: &Words,
    (home, from): (&str, Selection),
    back: bool,
) -> Result<CellPlaces, OsError> {
    let home = sheet_in(lines, home)?;
    let (start, end) = from.ends();
    let (start, end) = ((home.rows.start, start), (home.rows.start, end));
    let mut total = 0;
    let (mut first, mut last, mut before, mut after) = (None, None, None, None);
    for sheet in seen_sheets(lines, &home) {
        let table = Table::of(lines, &sheet);
        for row in table.rows() {
            let shown = results.get(table.first + row.start).map_or(&[][..], Vec::as_slice);
            for column in columns_with(words, &table.cells(&row), shown) {
                let place = (sheet.rows.start, Spot { line: row.start, letter: column });
                let it = Some((total, sheet.title, place));
                first = first.or(it);
                last = it;
                if place < start {
                    before = it;
                }
                if place > end {
                    after = after.or(it);
                }
                total += 1;
            }
        }
    }
    let next = if back { before.or(last) } else { after.or(first) };
    let name = |title: Option<usize>| title.map_or_else(String::new, |at| lines[at].text.clone());
    Ok(CellPlaces { total, next: next.map(|(at, title, (_, spot))| (at, name(title), spot)) })
}

/// The columns of a row whose cells have the words.
fn columns_with(words: &Words, cells: &[String], shown: &[ShownCell]) -> Vec<usize> {
    let has = |text: &str| !words.in_line(text).is_empty();
    let end = shown.iter().map(|cell| cell.column + 1).max().unwrap_or(0).max(cells.len());
    let is_found = |column: &usize| {
        cells.get(*column).is_some_and(|cell| has(cell))
            || shown_in(shown, *column).is_some_and(|cell| has(&cell.text))
    };
    (0..end).filter(is_found).collect()
}

/// Nobody can look at hidden sheets, except at the one that shows already.
fn seen_sheets(lines: &[Line], home: &Sheet) -> impl Iterator<Item = Sheet> {
    sheets_of(lines).into_iter().filter(move |sheet| sheet == home || !is_hidden(lines, sheet))
}

/// Marks the cells that a widget gets. The letters of these marks are columns.
pub fn mark_cells(seen: &mut Seen, words: &str) {
    let Some(table) = seen.table.as_ref().filter(|_| !words.is_empty()) else { return };
    let words = Words::new(words);
    let mut marks = vec![Vec::new(); seen.lines.len()];
    for row in rows_of(&seen.lines, table.separator) {
        let cells = cells_of(&text_of(&seen.lines[row.clone()]), table.separator);
        let shown = seen.results.get(row.start).map_or(&[][..], Vec::as_slice);
        let mark = |at| Mark { from: at, to: at + 1, look: MarkLook::Found };
        marks[row.start] = columns_with(&words, &cells, shown).into_iter().map(mark).collect();
    }
    seen.colors = marks;
}

/// The steps that put other words in cells: in the selected ones of the sheet `home`, or in all. What a formula shows
/// can't be replaced, only what is typed there.
pub fn replace_in(lines: &[Line], home: &str, replace: &Replace) -> Result<Vec<Step>, OsError> {
    let mut work = Work::new(lines, home);
    let (home, words) = (sheet_in(lines, home)?, Words::new(&replace.words));
    let block = replace.at.map(|at| at.block());
    let sheets: Vec<Sheet> = match block {
        Some(_) => vec![home],
        None => seen_sheets(lines, &home).collect(),
    };
    let separator = work.separator;
    // The number of lines can change, so the last sheet comes first.
    for sheet in sheets.iter().rev() {
        let rows = Table::of(lines, sheet).rows();
        let is_meant = |row: usize, column: usize| {
            let spot = Spot { line: rows[row].start, letter: column };
            block.is_none_or(|block: Block| block.has(spot))
        };
        work.rewrite(sheet, |row, text, _| {
            let mut new = text.to_string();
            for (column, cell) in cells_of(text, separator).iter().enumerate() {
                let places = words.in_line(cell);
                if !places.is_empty() && is_meant(row, column) {
                    new = with_cell(&new, separator, column, &replace.in_text(cell, &places));
                }
            }
            Some(new)
        })?;
    }
    let steps = work.steps();
    if steps.is_empty() && block.is_some() {
        let words: [(&str, &dyn std::fmt::Display); 1] = [("words", &replace.words)];
        let text = tr_with("“{words}” is not typed in this cell, so nothing was replaced", &words);
        return Err(OsError::File(text));
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use os_core::document::results::ShownKind;
    use os_core::document::{lines_of, text_of};

    use super::*;

    fn cell(line: usize, letter: usize) -> Selection {
        Selection::caret(Spot { line, letter })
    }

    fn next(lines: &[Line], words: &str, from: (usize, usize), back: bool) -> CellPlaces {
        let from = ("", cell(from.0, from.1));
        places_in(lines, &Vec::new(), &Words::new(words), from, back).unwrap()
    }

    #[test]
    fn it_goes_from_cell_to_cell_and_around() {
        let lines = lines_of("milk,Milk milk\n\"a\nmilk\",b\nc,milk");
        let at = |line, letter| Some((line, letter));
        let go = |from, back| {
            next(&lines, "milk", from, back).next.map(|(_, _, spot)| (spot.line, spot.letter))
        };
        assert_eq!(next(&lines, "milk", (0, 0), false).total, 4);
        assert_eq!(go((0, 0), false), at(0, 1));
        assert_eq!(go((0, 1), false), at(1, 0));
        assert_eq!(go((3, 1), false), at(0, 0));
        assert_eq!(go((0, 0), true), at(3, 1));
        assert_eq!(next(&lines, "tea", (0, 0), false), CellPlaces { total: 0, next: None });
    }

    #[test]
    fn results_are_found_too() {
        let lines = lines_of("=1+4,2");
        let shown = ShownCell {
            column: 0,
            text: "5".into(),
            kind: ShownKind::Number,
            exact: String::new(),
        };
        let from = ("", cell(0, 1));
        let found = places_in(&lines, &[vec![shown]], &Words::new("5"), from, false).unwrap();
        assert_eq!(found.next.unwrap().2, Spot { line: 0, letter: 0 });
    }

    #[test]
    fn other_words_come_only_into_the_cells_that_are_meant() {
        let done = |at| {
            let mut lines = lines_of("a,\"a,b\"\nc,A");
            let replace = Replace { words: "a".into(), with: "x,".into(), at };
            let steps = replace_in(&lines, "", &replace).unwrap_or_default();
            steps.iter().for_each(|step| step.apply(&mut lines).unwrap());
            text_of(&lines)
        };
        assert_eq!(done(None), "\"x,\",\"x,,b\"\nc,\"x,\"");
        assert_eq!(done(Some(cell(1, 1))), "a,\"a,b\"\nc,\"x,\"");
        assert_eq!(done(Some(cell(1, 0))), "a,\"a,b\"\nc,A");
    }
}

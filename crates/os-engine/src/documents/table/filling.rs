//! Goes on with some cells in others beside them: 1 and 2 with 3, a day with the next one, and a formula with the
//! same one about the next cells.

use std::ops::Range;

use os_core::document::cells::with_cell;
use os_core::document::content::{Content, NumberKind, has_comma, kind_of, meaning, words_for};
use os_core::{Line, OsError, Step};
use os_xlsx::{Place, translate};

use super::changes::Work;

/// Numbers that count on.
struct Series {
    first: f64,
    by: f64,
    format: Option<String>,
}

impl Work {
    pub(super) fn fill(&mut self, at: &str, from: &str) -> Result<(), OsError> {
        let (from, at) = (self.table().part(from)?, self.table().part(at)?);
        let rows = self.table().rows();
        let cells = |row| rows.get(row).map(|row| self.table().cells(row)).unwrap_or_default();
        let source: Vec<Vec<String>> = from.rows.clone().map(cells).collect();
        let source = |row: usize, column: usize| {
            source[row].get(from.columns.start + column).map_or("", String::as_str)
        };
        // Numbers count on to the side where there are more cells.
        let goes_right = at.columns.len() > from.columns.len() && at.rows.len() <= from.rows.len();
        let (lines, length) = match goes_right {
            true => (from.rows.len(), from.columns.len()),
            false => (from.columns.len(), from.rows.len()),
        };
        let has_comma = has_comma(self.separator);
        let series = |line: usize| {
            let word = |at| if goes_right { source(line, at) } else { source(at, line) };
            Series::new(&(0..length).map(word).collect::<Vec<_>>(), has_comma)
        };
        let series: Vec<Option<Series>> = (0..lines).map(series).collect();
        self.make_room(at.rows.end)?;
        self.rewrite(|row, text, separator| {
            if !at.rows.contains(&row) {
                return None;
            }
            let mut new = text.to_string();
            for column in at.columns.clone() {
                if from.rows.contains(&row) && from.columns.contains(&column) {
                    continue;
                }
                // The cell that this one repeats, and how far it is from the first one.
                let (r, down) = turn(row, &from.rows);
                let (c, right) = turn(column, &from.columns);
                let (line, along) = if goes_right { (r, right) } else { (c, down) };
                let words = source(r, c);
                let words = match (words.strip_prefix('='), &series[line]) {
                    (Some(formula), _) => {
                        let place = |row, column| Place::new(row as u32, column as u32);
                        let home = place(from.rows.start + r, from.columns.start + c);
                        format!("={}", translate(formula, home, place(row, column)))
                    }
                    (None, Some(series)) => series.at(along, has_comma),
                    (None, None) => words.into(),
                };
                new = with_cell(&new, separator, column, &words);
            }
            Some(new)
        })
    }

    /// Makes empty rows at the end, until there are so many.
    fn make_room(&mut self, count: usize) -> Result<(), OsError> {
        let missing = count.saturating_sub(self.table().rows().len());
        let new = vec![Line::default(); missing];
        self.do_step(Step::Lines { at: self.lines.len(), old: Vec::new(), new })
    }
}

/// Which one of the cells in `from` this place repeats, and how far it is from the first one.
fn turn(place: usize, from: &Range<usize>) -> (usize, isize) {
    let offset = place as isize - from.start as isize;
    (offset.rem_euclid(from.len() as isize) as usize, offset)
}

impl Series {
    /// One number alone is the same in all cells, but one day is followed by the next.
    fn new(words: &[&str], has_comma: bool) -> Option<Self> {
        let read = |words: &&str| match meaning(words, has_comma) {
            (Content::Number(number), format) => Some((number, format)),
            _ => None,
        };
        let all: Vec<(f64, Option<String>)> = words.iter().map(read).collect::<Option<_>>()?;
        let (first, format) = all.first()?.clone();
        let kind = format.as_deref().map_or(NumberKind::Plain, kind_of);
        // A currency would be lost.
        if format.is_some() && kind == NumberKind::Plain {
            return None;
        }
        let by = match all.get(1) {
            Some((second, _)) => second - first,
            None if matches!(kind, NumberKind::Moment(_)) => 1.0,
            None => return None,
        };
        let is_even = |(index, (number, _)): (usize, &(f64, Option<String>))| {
            (first + by * index as f64 - number).abs() <= 1e-9 * number.abs().max(1.0)
        };
        all.iter().enumerate().all(is_even).then_some(Series { first, by, format })
    }

    fn at(&self, index: isize, has_comma: bool) -> String {
        let number = self.first + self.by * index as f64;
        // 0.1 and 0.2 are followed by 0.3, and not by 0.30000000000000004.
        let number = format!("{number:.11e}").parse().unwrap_or(number);
        let words = words_for(&Content::Number(number), self.format.as_deref());
        if has_comma { words.replace('.', ",") } else { words }
    }
}

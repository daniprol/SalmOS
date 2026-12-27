//! Puts the rows of a table in another order. A formula is sorted by its result, and moves along with its row.

use std::cmp::Ordering;
use std::ops::Range;

use os_core::OsError;
use os_core::document::cells::{cells_of, with_cell};
use os_core::document::content::{Content, has_comma, meaning};
use os_core::document::results::{ShownCell, shown_in};
use os_xlsx::{Place, translate};

use super::changes::Work;
use super::reading::Part;

/// So many rows decide whether the first one has names.
const ROWS_TO_COMPARE: usize = 50;

impl Work {
    pub(super) fn sort(
        &mut self,
        by: &str,
        at: Option<&str>,
        down: bool,
        results: &[Vec<ShownCell>],
    ) -> Result<(), OsError> {
        let by = self.table().part(by)?;
        let key = by.columns.start;
        let rows = self.table().rows();
        let has_comma = has_comma(self.separator);
        let part = match at {
            Some(at) => self.table().part(at)?,
            None => {
                let block = self.block_around(by.rows.start, &rows);
                let first = rows[block.clone()].iter().take(ROWS_TO_COMPARE);
                let first = first.map(|row| {
                    self.table().cells(row).iter().map(|it| meaning(it, has_comma).0).collect()
                });
                let names = usize::from(has_names(&first.collect::<Vec<_>>()));
                Part { rows: block.start + names..block.end, ..self.table().part("1:1")? }
            }
        };
        let part = Part { rows: part.rows.start..part.rows.end.min(rows.len()), ..part };
        let mut order: Vec<(usize, Vec<String>, Content)> = Vec::new();
        for index in part.rows.clone() {
            let cells = self.table().cells(&rows[index]);
            let shown = results.get(rows[index].start).and_then(|it| shown_in(it, key));
            let words = shown.map(ShownCell::value).or(cells.get(key).map(String::as_str));
            let content = words.map_or(Content::Empty, |words| meaning(words, has_comma).0);
            order.push((index, cells, content));
        }
        // Equal rows keep their order, and empty cells are always at the end.
        order.sort_by(|(_, _, a), (_, _, b)| match (a, b) {
            (Content::Empty, _) | (_, Content::Empty) => rank(a).cmp(&rank(b)),
            _ if down => compare(b, a),
            _ => compare(a, b),
        });
        self.rewrite(|row, text, separator| {
            let (from, cells, _) = order.get(row.checked_sub(part.rows.start)?)?;
            let old = cells_of(text, separator);
            let mut new = text.to_string();
            for column in part.columns.clone() {
                let words = cells.get(column).map_or("", String::as_str);
                let place = |row: usize| Place::new(row as u32, column as u32);
                let words = match words.strip_prefix('=') {
                    Some(formula) => format!("={}", translate(formula, place(*from), place(row))),
                    None => words.into(),
                };
                // A short row stays short.
                if old.get(column).map_or("", String::as_str) != words {
                    new = with_cell(&new, separator, column, &words);
                }
            }
            Some(new)
        })
    }

    /// The rows around this one, up to the next empty ones. So the sums below a table stay there.
    fn block_around(&self, row: usize, rows: &[Range<usize>]) -> Range<usize> {
        let is_empty = |row: &Range<usize>| self.table().cells(row).iter().all(String::is_empty);
        let row = row.min(rows.len().saturating_sub(1));
        let start = rows[..row].iter().rposition(is_empty).map_or(0, |empty| empty + 1);
        let end = rows[row..].iter().position(is_empty).map_or(rows.len(), |empty| row + empty);
        start..end.max(start)
    }
}

fn rank(content: &Content) -> u8 {
    match content {
        Content::Number(_) => 0,
        Content::Text(_) | Content::Formula(_) => 1,
        Content::Bool(_) => 2,
        Content::Error(_) => 3,
        Content::Empty => 4,
    }
}

fn compare(a: &Content, b: &Content) -> Ordering {
    match (a, b) {
        (Content::Number(a), Content::Number(b)) => a.total_cmp(b),
        (Content::Text(a), Content::Text(b)) => a.to_lowercase().cmp(&b.to_lowercase()),
        (Content::Bool(a), Content::Bool(b)) => a.cmp(b),
        _ => rank(a).cmp(&rank(b)),
    }
}

/// Whether the first row has the names of the columns.
fn has_names(rows: &[Vec<Content>]) -> bool {
    let Some((first, others)) = rows.split_first() else { return false };
    let is_text = |cell: &Content| matches!(cell, Content::Text(_));
    let is_name = |cell: &Content| is_text(cell) || *cell == Content::Empty;
    let has_values = others.iter().flatten().any(|cell| !is_name(cell));
    first.iter().any(is_text) && first.iter().all(is_name) && (first.len() > 1 || has_values)
}

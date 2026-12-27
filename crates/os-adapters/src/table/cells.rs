//! From the lines of a table to cells that can be calculated, and from their results to what the cells show.

use std::collections::HashSet;

use os_core::Line;
use os_core::document::cells::{cells_of, rows_of, separator_of};
use os_core::document::content::{self, has_comma, meaning};
use os_core::document::results::{Results, ShownCell, ShownKind};
use os_core::document::text_of;
use os_xlsx::live::{Shown, Table, TableCell, calculate as calculate_tables};
use os_xlsx::{Content, Place};

/// How the only sheet of a CSV file is called in a formula, if somebody wants to.
const SHEET: &str = "Sheet1";

/// What the formulas of a CSV file show, one list for each line. `None` when it can't be done at all.
pub fn calculate(lines: &[Line], timezone: &str) -> Option<Results> {
    let separator = separator_of(&lines.first()?.text);
    let comma = has_comma(separator);
    let rows = rows_of(lines, separator);
    let mut cells = Vec::new();
    // Places with words of their own. They show these, and not a number in the way of another country.
    let mut written = HashSet::new();
    for (row, range) in (0..).zip(&rows) {
        for (column, words) in (0..).zip(cells_of(&text_of(&lines[range.clone()]), separator)) {
            let (meant, format) = meaning(&words, comma);
            let at = Place::new(row, column);
            if !matches!(meant, content::Content::Empty | content::Content::Formula(_)) {
                written.insert(at);
            }
            cells.push(TableCell { at, content: content_of(meant), format });
        }
    }
    let table = Table { name: SHEET.into(), cells };
    let shown = calculate_tables(&[table], &[], timezone)?.pop()?;
    let mut results = vec![Vec::new(); lines.len()];
    for shown in shown.into_iter().filter(|shown| !written.contains(&shown.at)) {
        // Results can spill into rows that the file doesn't have.
        if let Some(line) = rows.get(shown.at.row as usize) {
            results[line.start].push(cell(shown, comma));
        }
    }
    Some(results)
}

fn cell(shown: Shown, has_comma: bool) -> ShownCell {
    let exact = match &shown.content {
        // Such as a number with a format, or 1/3, which has more digits than anybody wants to see.
        Content::Number(number) => number.to_string(),
        _ => String::new(),
    };
    let kind = match shown.content {
        Content::Number(_) => ShownKind::Number,
        Content::Error(_) => ShownKind::Error,
        _ => ShownKind::Words,
    };
    let is_plain = |sign: char| sign.is_ascii_digit() || matches!(sign, '-' | '.');
    let is_plain_number = kind == ShownKind::Number && shown.text.chars().all(is_plain);
    let text = match is_plain_number && has_comma {
        true => shown.text.replace('.', ","),
        false => shown.text,
    };
    let exact = if has_comma { exact.replace('.', ",") } else { exact };
    let exact = if exact == text { String::new() } else { exact };
    ShownCell { column: shown.at.column as usize, text, kind, exact }
}

fn content_of(meant: content::Content) -> Content {
    match meant {
        content::Content::Empty => Content::Empty,
        content::Content::Number(number) => Content::Number(number),
        content::Content::Text(text) => Content::Text(text),
        content::Content::Bool(is_true) => Content::Bool(is_true),
        content::Content::Error(error) => Content::Error(error),
        content::Content::Formula(formula) => Content::Formula(formula),
    }
}

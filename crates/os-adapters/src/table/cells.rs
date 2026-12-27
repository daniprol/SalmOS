//! From the lines of a table to cells that can be calculated, and from their results to what the cells show.

use std::collections::HashSet;
use std::ops::Range;

use os_core::document::cells::{CELL, cells_of, rows_of};
use os_core::document::charts::is_chart;
use os_core::document::content::{self, has_comma, meaning};
use os_core::document::looks::style_of;
use os_core::document::results::{Results, ShownCell, ShownKind};
use os_core::document::sheets::{Sheet, separator_in, sheets_of};
use os_core::document::text_of;
use os_core::{Line, LineKind};
use os_xlsx::live::{Shown, Table, TableCell, calculate as calculate_tables};
use os_xlsx::{Content, Name, Place};

/// How the only sheet of a CSV file is called in a formula, if somebody wants to.
const SHEET: &str = "Sheet1";

/// What the cells show, one list for each line. `None` when it can't be done at all.
pub fn calculate(lines: &[Line], timezone: &str) -> Option<Results> {
    let separator = separator_in(lines);
    let comma = has_comma(separator);
    let sheets = sheets_of(lines);
    let rows: Vec<Vec<Range<usize>>> =
        sheets.iter().map(|sheet| rows_of(&lines[sheet.rows.clone()], separator)).collect();
    // Places with words of their own. They show these, and not a number in the way of another country.
    let mut written = HashSet::new();
    let mut tables = Vec::new();
    for (index, (sheet, rows)) in sheets.iter().zip(&rows).enumerate() {
        let lines_here = &lines[sheet.rows.clone()];
        let name = if sheet.title.is_some() { sheet.name(lines) } else { SHEET };
        let mut table = Table { name: name.into(), cells: Vec::new() };
        for (row, range) in (0..).zip(rows) {
            let row_lines = &lines_here[range.clone()];
            for (column, words) in (0..).zip(cells_of(&text_of(row_lines), separator)) {
                let (meant, typed) = meaning(&words, comma);
                let at = Place::new(row, column);
                let format = style_of(&row_lines[0].cells, column as usize).format;
                let is_result =
                    matches!(meant, content::Content::Empty | content::Content::Formula(_));
                if !is_result && format.is_none() {
                    written.insert((index, at));
                }
                // A formula of a CSV file takes the format of its cells. In a book the file says how it shows.
                let is_plain =
                    sheet.title.is_some() && matches!(meant, content::Content::Formula(_));
                let format = format.or(typed).or_else(|| is_plain.then(|| "general".into()));
                table.cells.push(TableCell { at, content: content_of(meant), format });
            }
        }
        tables.push(table);
    }
    let shown = calculate_tables(&tables, &names_in(lines, &sheets), timezone)?;
    let mut results = vec![Vec::new(); lines.len()];
    for (index, shown) in shown.into_iter().enumerate() {
        for shown in shown.into_iter().filter(|shown| !written.contains(&(index, shown.at))) {
            // Results can spill into rows that the file doesn't have.
            if let Some(row) = rows[index].get(shown.at.row as usize) {
                results[sheets[index].rows.start + row.start].push(cell(shown, comma));
            }
        }
    }
    Some(results)
}

/// The names that formulas can use, which stand before the first sheet.
fn names_in(lines: &[Line], sheets: &[Sheet]) -> Vec<Name> {
    let names = lines.iter().take_while(|line| line.kind == LineKind::Name);
    let names = names.filter(|line| !is_chart(line));
    let name = |line: &Line| {
        let parts = cells_of(&line.text, CELL);
        let of_sheet = parts.get(2).filter(|sheet| !sheet.is_empty());
        let sheet = of_sheet
            .and_then(|name| sheets.iter().position(|sheet| sheet.name(lines) == name.as_str()));
        let formula = parts.get(1)?.trim_start_matches('=').to_string();
        Some(Name { name: parts.first()?.clone(), sheet, formula })
    };
    names.filter_map(name).collect()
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

pub(super) fn content_of(meant: content::Content) -> Content {
    match meant {
        content::Content::Empty => Content::Empty,
        content::Content::Number(number) => Content::Number(number),
        content::Content::Text(text) => Content::Text(text),
        content::Content::Bool(is_true) => Content::Bool(is_true),
        content::Content::Error(error) => Content::Error(error),
        content::Content::Formula(formula) => Content::Formula(formula),
    }
}

//! Rows as text: a tab between the cells and a line for each row, as every spreadsheet copies them.

use super::{Fit, GivenRow, Values, fit};
use crate::document::cells::{cells_of, rows_of, separator_of};
use crate::document::{as_copied, lines_of, text_of};
use crate::ui::UiNode;

/// The rows of a widget as other programs want them. A letter or a task is one line.
pub fn as_text(node: &UiNode, rows: &[usize]) -> String {
    let row = |at: &usize| -> Option<String> {
        let cells = match node {
            UiNode::Table { rows, .. } => rows.get(*at)?.clone(),
            UiNode::List { items, .. } => return items.get(*at).cloned(),
            UiNode::Checkbox { label, .. } => return Some(label.clone()),
            UiNode::Feed { rows, first, .. } => {
                let row = rows.get(at.checked_sub(*first)?)?;
                vec![row.title.clone(), row.line.clone(), row.note.clone()]
            }
            UiNode::Row { gives, .. } => {
                super::words_in(node, gives).into_iter().map(|it| value_in(it, gives)).collect()
            }
            _ => return None,
        };
        Some(cells.iter().map(|cell| as_copied(cell)).collect::<Vec<_>>().join("\t"))
    };
    rows.iter().filter_map(row).collect::<Vec<_>>().join("\n")
}

/// Only the value of `Due 2027-01-10`, so that a table can count and sort it.
fn value_in(words: String, gives: &Values) -> String {
    let texts = gives.values().map(|it| it.as_str().map_or_else(|| it.to_string(), String::from));
    let is_word = |text: &String| words.split_whitespace().any(|it| it == text);
    texts.filter(is_word).max_by_key(String::len).unwrap_or(words)
}

/// The rows of such a text, from any program. Without `names`, the first row has them when they are just the `fields` that
/// somebody wants. In all other cases it is a row like the others, because nobody should lose the first task of a list.
pub fn rows_in_text(text: &str, names: Option<&[String]>, fields: &[String]) -> Vec<GivenRow> {
    let mut rows = cells_in(text, '\t');
    let has_names =
        names.is_none() && rows.len() > 1 && matches!(fit(&rows[0], fields), Fit::ByName { .. });
    let own = if has_names { rows.remove(0) } else { Vec::new() };
    let names = names.unwrap_or(&own);
    rows.iter().map(|row| GivenRow::of_cells(names, row)).collect()
}

/// The rows of a CSV file. Its first row has the names, unless there is only one column: that can be a plain list.
pub fn rows_in_table(text: &str) -> Vec<GivenRow> {
    let separator = separator_of(text.lines().next().unwrap_or_default());
    let mut rows = cells_in(text, separator);
    let has_names = rows.len() > 1 && rows[0].len() > 1;
    let names = if has_names { rows.remove(0) } else { Vec::new() };
    rows.iter().map(|row| GivenRow::of_cells(&names, row)).collect()
}

/// All rows that are not empty.
fn cells_in(text: &str, separator: char) -> Vec<Vec<String>> {
    let lines = lines_of(text.trim_start_matches('\u{feff}').trim_end_matches(['\n', '\r']));
    let cells = |row| cells_of(&text_of(&lines[row]), separator);
    let mut rows: Vec<Vec<String>> = rows_of(&lines, separator).into_iter().map(cells).collect();
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    rows
}

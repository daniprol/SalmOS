//! Files that are no text, for whoever only knows texts: an agent that reads a file, and the question whether it may
//! change one. An Excel file is its sheets then, each row with its number, and formulas with what they come to.

use std::fmt::Write;

use os_core::document::cells::{BREAK, CELL, cells_of};
use os_core::document::column_name;
use os_core::document::looks::{CellLook, comment_on};
use os_core::document::results::{Results, shown_in};
use os_core::document::sheets::{is_book, sheets_of};
use os_core::{ChangeKind, Line, LineKind, OsError, tr, tr_with};
use serde_json::json;

use super::commenting;
use crate::effects::{Outcome, Request, Workspace, file_read};
use crate::runtime::Runtime;

impl Runtime {
    /// Reading such a file as a text, for a background thread because it takes time.
    pub(crate) fn read_as_text(
        &self,
        request: &Request,
        path: &str,
        lines: Option<[usize; 2]>,
    ) -> Result<impl FnOnce() -> Result<Outcome, OsError> + Send + use<>, OsError> {
        let text = self.text_of(self.workspace_of(request)?.clone(), path)?;
        let path = path.to_string();
        Ok(move || Ok(file_read(&path, &text()?, lines)))
    }

    /// The same, for whoever needs only the text.
    pub(crate) fn text_of(
        &self,
        workspace: Workspace,
        path: &str,
    ) -> Result<impl FnOnce() -> Result<String, OsError> + Send + use<>, OsError> {
        let missing = || OsError::File(tr("this file can't be opened").into());
        let read = self.format_of(path).ok_or_else(missing)?.read.clone();
        let (calculator, path) = (self.calculator.clone(), path.to_string());
        Ok(move || {
            let file = read(&workspace.read_whole_document(&path)?)?.lines;
            let calculator = calculator.filter(|_| is_book(&file));
            // A book whose formulas are too much for this computer can still be read.
            let results = calculator.and_then(|results_of| results_of(&file).ok());
            Ok(with_results(&file, &results.unwrap_or_default()))
        })
    }

    /// Makes a new file with nothing in it. No text can become such a file.
    pub(crate) fn make_document(
        &self,
        request: &Request,
        path: &str,
        content: &str,
    ) -> Result<Outcome, OsError> {
        if !content.is_empty() {
            return Err(OsError::Invalid(format!(
                "`{path}` is no text. Write it without content, which makes a new file, and then open and \
                 change it in its app"
            )));
        }
        let missing = || OsError::File(tr("this file can't be opened").into());
        let format = self.format_of(path).ok_or_else(missing)?;
        let workspace = self.workspace_of(request)?;
        if workspace.exists(path) {
            return Err(OsError::File(tr_with("`{path}` already exists", &[("path", &path)])));
        }
        let made_folder = workspace.missing_folder(path);
        workspace.save_whole_document(path, &(format.write)(&[], &[])?)?;
        Ok(Outcome {
            msg_type: "file_written",
            payload: json!({ "path": path }),
            files_changed: true,
            change: Some(ChangeKind::PathMade { path: path.into(), kept: None }),
            made_folder,
            ..Outcome::default()
        })
    }
}

/// The lines as a person reads them, to compare two versions.
pub(super) fn readable(lines: &[Line]) -> String {
    if !is_book(lines) {
        let words = lines.iter().map(|line| {
            let comments = line.comments.iter().map(|it| {
                let done = if it.is_done { " ✓" } else { "" };
                format!(" [{}{done}]", it.in_words())
            });
            line.in_words() + &comments.collect::<String>()
        });
        return words.collect::<Vec<_>>().join("\n");
    }
    lines.iter().map(|line| words_of(line) + "\n").collect()
}

fn words_of(line: &Line) -> String {
    match line.kind {
        LineKind::Sheet => format!("# {}", line.text),
        _ => line.text.replace(CELL, "\t").replace(BREAK, " "),
    }
}

/// Empty rows are left out.
fn with_results(lines: &[Line], results: &Results) -> String {
    if !is_book(lines) {
        let words = lines.iter().map(Line::in_words).collect::<Vec<_>>().join("\n");
        return words + &commenting::in_text(lines);
    }
    let mut text = String::new();
    let sheets = sheets_of(lines);
    let names = lines.iter().take_while(|line| line.kind == LineKind::Name);
    for name in names {
        let _ = writeln!(text, "{}", words_of(name));
    }
    for sheet in sheets {
        let _ = writeln!(text, "# {}", sheet.name(lines));
        let rows = &lines[sheet.rows.clone()];
        let width = rows.iter().map(filled).max().unwrap_or(0);
        // Without the letters, a model takes the numbers of the rows for the column A.
        let letters: String = (0..width).map(|it| format!("\t{}", column_name(it))).collect();
        if width > 0 {
            let _ = writeln!(text, "{letters}");
        }
        for (row, line) in rows.iter().enumerate() {
            let shown = results.get(sheet.rows.start + row);
            let mut cells = cells_of(&line.text, CELL);
            cells.resize(cells.len().max(filled(line)), String::new());
            let cells = cells.into_iter().enumerate();
            let cells = cells.map(|(column, cell)| {
                let shown = shown.and_then(|shown| shown_in(shown, column));
                let shown = shown.filter(|_| cell.starts_with('='));
                let cell = cell.replace([BREAK, '\n'], " ");
                let cell = shown.map_or(cell.clone(), |shown| format!("{cell} is {}", shown.text));
                let comment = comment_on(&line.cells, column).map(|it| it.replace('\n', " "));
                comment.map_or(cell.clone(), |comment| format!("{cell} (comment: {comment})"))
            });
            let cells: Vec<String> = cells.collect();
            if cells.iter().any(|cell| !cell.is_empty()) {
                let _ = writeln!(text, "{}\t{}", row + 1, cells.join("\t"));
            }
        }
    }
    text
}

/// How many cells a row has, without the empty ones at its end. There can be a comment on an empty cell.
fn filled(row: &Line) -> usize {
    let comments = row.cells.iter().filter(|mark| matches!(mark.look, CellLook::Comment(_)));
    let cells = cells_of(&row.text, CELL);
    let last = cells.iter().rposition(|cell| !cell.is_empty()).map_or(0, |last| last + 1);
    comments.map(|mark| mark.to).max().unwrap_or(0).max(last)
}

#[cfg(test)]
mod tests {
    use os_core::document::looks::CellMark;
    use os_core::document::results::{ShownCell, ShownKind};

    use super::*;

    #[test]
    fn a_book_as_a_text_has_the_numbers_of_rows_and_the_results() {
        let line = |kind, text: &str| Line { kind, ..Line::from(&*text.replace('|', "\u{1f}")) };
        let rows = ["Tea|3", "", "Sum|=B1*2"].map(|text| line(LineKind::Row, text));
        let mut lines = vec![line(LineKind::Name, "Rate|=2|"), line(LineKind::Sheet, "Prices")];
        lines.extend(rows);
        let look = CellLook::Comment("Which\none?".into());
        lines[3].cells = vec![CellMark { from: 1, to: 2, look }];
        let shown = ShownCell {
            column: 1,
            text: "6.00".into(),
            kind: ShownKind::Number,
            exact: "6".into(),
        };
        let results = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new(), vec![shown]];
        let text = "Rate\t=2\t\n# Prices\n\tA\tB\n1\tTea\t3\n2\t\t (comment: Which one?)\n3\tSum\t=B1*2 is 6.00\n";
        assert_eq!(with_results(&lines, &results), text);
        assert_eq!(readable(&lines), "Rate\t=2\t\n# Prices\nTea\t3\n\nSum\t=B1*2\n");
    }
}

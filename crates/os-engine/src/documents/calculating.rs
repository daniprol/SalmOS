//! The results of the formulas in a table. Another program works them out after each change, on a background
//! thread. Until it has answered, the rows keep the results that they had, so nothing on the screen flickers.

use std::ops::Range;

use os_core::document::Block;
use os_core::document::results::{self, Results, ShownCell, ShownKind};
use os_core::document::sheets::separator_in;
use os_core::{OsError, Spot, Step, tr_with};
use serde_json::{Value, json};

use super::Document;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// What the cells of a document show, and how far that is.
#[derive(Default)]
pub(super) struct Calculated {
    /// One list for each line, or none at all.
    pub results: Results,
    /// The version that they were made for.
    version: Option<u64>,
    /// Somebody works on them.
    is_running: bool,
}

impl Document {
    /// Whether somebody has to calculate it now.
    fn starts_calculating(&mut self) -> bool {
        if self.calculated.is_running || self.calculated.version == Some(self.version) {
            return false;
        }
        let has_formulas = self.lines().iter().any(|line| line.text.contains('='));
        if has_formulas {
            self.calculated.is_running = true;
        } else {
            self.calculated.results.clear();
            self.calculated.version = Some(self.version);
        }
        has_formulas
    }

    /// What the cells in some lines show, or nothing when it is only what they say.
    pub(super) fn results(&self, lines: Range<usize>) -> Results {
        self.calculated.results.get(lines).map(<[_]>::to_vec).unwrap_or_default()
    }

    /// What formulas come to, by the names of their cells, for an agent. The errors come first when there are more
    /// than `most`.
    pub(super) fn results_by_name(&self, sheet: &str, most: usize) -> Value {
        if self.calculated.is_running {
            return json!("still being calculated, look again");
        }
        let Ok(table) = self.table(sheet) else { return json!({}) };
        let rows = table.rows().into_iter().enumerate();
        let mut cells: Vec<(usize, &ShownCell)> = rows
            .flat_map(|(row, lines)| {
                let shown = self.calculated.results.get(table.first + lines.start);
                shown.into_iter().flatten().map(move |cell| (row, cell))
            })
            .collect();
        cells.sort_by_key(|(_, cell)| cell.kind != ShownKind::Error);
        let name = |line, letter| Block::from(Spot { line, letter }).name();
        let named = cells.iter().map(|(row, cell)| (name(*row, cell.column), json!(cell.text)));
        Value::Object(named.take(most).collect())
    }

    /// Keeps the results next to their lines.
    pub(super) fn move_results(&mut self, step: &Step) {
        if !self.calculated.results.is_empty() {
            let separator = separator_in(self.lines());
            let Step::Lines { at, old, new } = step;
            results::follow(&mut self.calculated.results, *at, old, new, separator);
        }
    }

    /// The results for the lines as they were at `version`. They go along with what was changed since then.
    fn take_results(&mut self, version: u64, results: Results) {
        self.calculated = Calculated { results, version: Some(version), is_running: false };
        for step in self.steps_since(version) {
            self.move_results(&step);
        }
    }
}

impl Runtime {
    /// Starts to calculate the tables that have changed.
    pub(crate) fn calculate_documents(&mut self) {
        let Some(calculator) = &self.calculator else { return };
        for (path, document) in &mut self.documents.loaded {
            if !is_table(path) || !document.starts_calculating() {
                continue;
            }
            let (lines, version) = (document.lines().to_vec(), document.version);
            let (path, calculator) = (path.clone(), calculator.clone());
            self.jobs.spawn(
                move || calculator(&lines),
                move |result| {
                    let result = result.unwrap_or_else(|reason| Err(OsError::Invalid(reason)));
                    JobResult::Calculated { path, version, result }
                },
            );
        }
    }

    pub(crate) fn show_results(
        &mut self,
        path: &str,
        version: u64,
        result: Result<Results, OsError>,
    ) {
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        match result {
            Ok(results) => document.take_results(version, results),
            Err(error) => {
                document.take_results(version, Results::new());
                let text = tr_with(
                    "The formulas in {path} can't be calculated: {error}",
                    &[("path", &path), ("error", &error)],
                );
                for window_id in self.documents.windows_of(path) {
                    self.set_error(&window_id, Some(text.clone()));
                }
            }
        }
        self.announce_document(path);
    }
}

/// Whether the lines of a file are the rows of a table.
pub(crate) fn is_table(path: &str) -> bool {
    let ending = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    matches!(ending.as_str(), "csv" | "tsv" | "xlsx" | "xlsm")
}

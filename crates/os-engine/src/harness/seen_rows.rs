//! What a run knows of the lines of open documents, so that it never writes into the wrong row.
//!
//! An agent names cells, such as `E4`. When somebody puts in a row or sorts the table while it thinks, `E4` is
//! another cell. So a run remembers a hash of each line when it reads a file. A change of a table works only where
//! the lines are still as it knows them. Changes elsewhere don't matter: both can work in one table.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use os_core::{ChangeKind, Line, OsError, Step};

use crate::runtime::Runtime;

/// The hashes of the lines of each file, by its path.
#[derive(Default)]
pub(super) struct SeenRows(HashMap<String, Vec<u64>>);

impl Runtime {
    /// A run has read a file. Only what a window has open can change by the names of cells.
    pub(super) fn note_rows(&mut self, id: &str, path: &str) {
        let rows = self.documents.open_lines(path).map(hashes);
        let Some(task) = self.harness.task(id) else { return };
        match rows {
            Some(rows) => task.seen_rows.0.insert(path.into(), rows),
            None => task.seen_rows.0.remove(path),
        };
    }

    /// A run has written a file as a whole.
    pub(super) fn forget_rows(&mut self, id: &str, path: &str) {
        if let Some(task) = self.harness.task(id) {
            task.seen_rows.0.remove(path);
        }
    }

    /// The same for the files that its command has changed. When nobody knows which ones, it can be all.
    pub(super) fn forget_rows_after_command(&mut self, id: &str) {
        let mut changes = self.history.part(0..self.history.position()).iter().rev();
        let latest = changes.find(|change| change.run.as_deref() == Some(id));
        let Some(ChangeKind::FilesChanged { files, .. }) = latest.map(|change| &change.kind) else {
            return;
        };
        let changed: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
        if let Some(task) = self.harness.task(id) {
            let is_kept = |path: &String| !changed.is_empty() && !changed.contains(path);
            task.seen_rows.0.retain(|path, _| is_kept(path));
        }
    }

    /// Fails when the lines that a run wants to change are not those that it knows. What it never read is no
    /// problem: the permission gate decides about that.
    pub(crate) fn check_rows(
        &self,
        run: Option<&str>,
        path: &str,
        steps: &[Step],
    ) -> Result<(), OsError> {
        let task = self.harness.tasks.iter().find(|task| Some(task.id.as_str()) == run);
        let Some(rows) = task.and_then(|task| task.seen_rows.0.get(path)) else { return Ok(()) };
        let mut rows = rows.clone();
        for step in steps {
            let Step::Lines { at, old, .. } = step;
            if rows.get(*at..at + old.len()) != Some(&hashes(old)[..]) {
                return Err(OsError::File(format!(
                    "somebody else changed these rows of `{path}` since you last read it, so nothing \
                     was changed. Read it again with `fs_ops`: the rows may have other numbers now"
                )));
            }
            follow(&mut rows, step);
        }
        Ok(())
    }

    /// A run has changed a document itself. What others changed elsewhere stays unknown to it.
    pub(crate) fn note_own_steps(&mut self, run: Option<&str>, path: &str, steps: &[Step]) {
        let Some(task) = run.and_then(|run| self.harness.task(run)) else { return };
        let Some(rows) = task.seen_rows.0.get_mut(path) else { return };
        steps.iter().for_each(|step| follow(rows, step));
    }
}

/// Does what a step does to the lines.
fn follow(rows: &mut Vec<u64>, Step::Lines { at, old, new }: &Step) {
    let start = (*at).min(rows.len());
    rows.splice(start..(at + old.len()).clamp(start, rows.len()), hashes(new));
}

fn hashes(lines: &[Line]) -> Vec<u64> {
    let hash = |line: &Line| {
        let mut hasher = DefaultHasher::new();
        line.text.hash(&mut hasher);
        hasher.finish()
    };
    lines.iter().map(hash).collect()
}

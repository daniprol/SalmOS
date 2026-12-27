//! Work of an app in WebAssembly that takes longer than a message may, see [`os_core::Command::Compute`]. Its program runs
//! once more, on a background thread, and gets the files that it named.

use std::fs::File;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use os_core::{App, Computer, Job, OsError};
use serde_json::{Value, json};

use super::space_files::inside;
use super::{Outcome, Request, Workspace};
use crate::runtime::Runtime;

/// The answer to [`os_core::Command::Compute`].
pub(crate) const COMPUTED: &str = "computed";

/// The work that a window waits for.
pub(crate) struct Computing {
    window_id: String,
    is_over: Arc<AtomicBool>,
}

impl Runtime {
    pub(crate) fn compute(&mut self, request: Request, files: &[String], input: Value) {
        self.stop_computing(&request.window_id);
        let ready = self.ready_to_compute(&request, files, input);
        let (computer, job) = match ready {
            Ok(ready) => ready,
            Err(error) => return self.finish(request, Err(error)),
        };
        let is_over = job.is_over.clone();
        self.computing
            .push(Computing { window_id: request.window_id.clone(), is_over: is_over.clone() });
        self.run_in_background(request, move || {
            let answer = computer(job);
            // The window has forgotten it.
            if is_over.swap(true, Ordering::Relaxed) {
                return Ok(Outcome::default());
            }
            answer.map(computed)
        });
    }

    fn ready_to_compute(
        &self,
        request: &Request,
        files: &[String],
        input: Value,
    ) -> Result<(Computer, Job), OsError> {
        let window = self.windows.get(&request.window_id);
        let window = window.ok_or_else(|| OsError::UnknownWindow(request.window_id.clone()))?;
        let workspace = match &window.trial {
            Some(trial) => trial.room.workspace(),
            None => self.workspace_of(request)?,
        };
        // The program knows them by the names that it has for them in its workspace.
        let folder = self.folder_of_window(&request.window_id);
        let name_of = |path: &str| {
            folder.as_deref().and_then(|folder| inside(folder, path)).unwrap_or(path).to_string()
        };
        let computer = computer_of(window.app.as_ref())?;
        Ok((computer, Job { input, files: open(workspace, files, name_of)?, ..Job::default() }))
    }

    /// Lets the work of a window end without an answer.
    pub(crate) fn stop_computing(&mut self, window_id: &str) {
        self.computing.retain(|it| {
            let is_other = it.window_id != window_id;
            if !is_other {
                it.is_over.store(true, Ordering::Relaxed);
            }
            is_other && !it.is_over.load(Ordering::Relaxed)
        });
    }
}

/// Does the same at once, for an app that is tested.
pub(crate) fn compute_now(
    app: &dyn App,
    workspace: &Workspace,
    files: &[String],
    input: Value,
) -> Result<Outcome, OsError> {
    let files = open(workspace, files, |path| path.to_string())?;
    computer_of(app)?(Job { input, files, ..Job::default() }).map(computed)
}

fn computed(answer: Value) -> Outcome {
    Outcome { msg_type: COMPUTED, payload: json!({ "answer": answer }), ..Outcome::default() }
}

fn computer_of(app: &dyn App) -> Result<Computer, OsError> {
    app.computer().ok_or_else(|| {
        OsError::Invalid("only an app that is a WebAssembly program can use `compute`".into())
    })
}

/// Opens the files before the program starts, so that it can only ever reach these.
fn open(
    workspace: &Workspace,
    files: &[String],
    name_of: impl Fn(&str) -> String,
) -> Result<Vec<(String, File)>, OsError> {
    let open = |path: &String| {
        let file = File::open(workspace.existing(path)?);
        let file = file.map_err(|error| OsError::File(format!("{path}: {error}")))?;
        Ok((name_of(path), file))
    };
    files.iter().map(open).collect()
}

#[cfg(test)]
mod tests;

//! `patch_window`: a change is tried in a copy first, see [`crate::builds::checks::rehearsal`]. What crashes there
//! never reaches the person, and the agent gets the error at once instead of believing that all is well.

use std::collections::BTreeSet;

use os_core::{Capability, OsError, ToolResult};
use serde_json::{Value, json};

use super::task::Wait;
use super::tools::Ran;
use crate::builds::checks::rehearsal::{Rehearsal, Tried, can_rehearse, rehearse};
use crate::builds::code::{Files, SAMPLES};
use crate::history::Author;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// How much of the person's files is copied for it.
const MAX_FILES: usize = 40;
const MAX_FILE_BYTES: usize = 200_000;
const MAX_BYTES: usize = 1_000_000;
/// A longer text in quotes is no name of a file.
const MAX_NAME: usize = 200;
/// How many texts are looked up.
const MAX_NAMES: usize = 500;

/// What `patch_window` wants.
pub struct AppChange {
    pub run: String,
    pub window_id: String,
    pub lua: String,
    pub is_new: bool,
}

impl Runtime {
    pub(super) fn change_app(&mut self, change: AppChange) -> Result<Ran, String> {
        let rehearsal = self.rehearsal_of(&change).map_err(|error| self.explain(error))?;
        let Some(rehearsal) = rehearsal else { return self.make_change(&change).map(Ran::Now) };
        let ticket = self.next_id();
        let fits = self.fits.clone();
        let code = self.agent_code(&change.window_id);
        let change = Box::new(change);
        self.jobs.spawn(
            move || rehearse(&rehearsal, fits.as_ref()),
            move |tried| JobResult::AppTried { ticket, code, change, tried },
        );
        Ok(Ran::Later(ticket))
    }

    /// The rehearsal is over. `code` is what agents had written for the window when it began.
    pub(crate) fn app_tried(
        &mut self,
        ticket: u64,
        code: &[String],
        change: &AppChange,
        tried: Result<Tried, String>,
    ) {
        let waits = |task: &super::Task| matches!(&task.waiting_for, Wait::Result { ticket: its, .. } if *its == ticket);
        let Some(task) = self.harness.tasks.iter().find(|task| waits(task)) else {
            return;
        };
        // Looks are worth one more round, but not two.
        let failed_before = task.history.iter().any(|(call, result)| {
            matches!(call, os_core::ToolCall::PatchWindow { .. }) && !result.ok
        });
        let result = match tried {
            // The checks themselves crashed, which says nothing about the app.
            Err(_) => self.make_change(change),
            Ok(Tried { crashes, .. }) if !crashes.is_empty() => Err(format!(
                "nothing was changed. The code was tried in a copy of the app first, with every widget \
                 used once, and this went wrong there:\n- {}",
                crashes.join("\n- ")
            )),
            Ok(Tried { misfits, .. }) if !misfits.is_empty() && !failed_before => Err(format!(
                "nothing was changed yet. The code works in a copy of the app, but this looks wrong \
                 there. Send it again with these repaired:\n- {}",
                misfits.join("\n- ")
            )),
            Ok(_) if !change.is_new && self.agent_code(&change.window_id) != code => Err(format!(
                "the code of `{}` was changed by somebody else meanwhile. Look at it again with \
                 `inspect_ui`, then decide",
                change.window_id
            )),
            Ok(_) => self.make_change(change),
        };
        let result = result.map_or_else(ToolResult::error, ToolResult::ok);
        self.results.push_back((ticket, result));
    }

    /// Changes what the person sees. The answer has the widgets, so that nobody has to look again.
    fn make_change(&mut self, change: &AppChange) -> Result<Value, String> {
        let AppChange { run, window_id, lua, is_new } = change;
        let by = Author::run(run);
        let changed = if *is_new {
            self.open_app_from_source(by, window_id, lua)
        } else {
            self.patch_app(by, window_id, lua).map(|()| window_id.clone())
        };
        let id = changed.map_err(|error| self.explain(error))?;
        let mut answer = json!({ if *is_new { "opened" } else { "changed" }: id });
        self.add_look(&id, &mut answer);
        Ok(answer)
    }

    /// Adds what a window shows to an answer for the agent, unless it is private or foreign.
    pub(super) fn add_look(&mut self, window_id: &str, answer: &mut Value) {
        if self.private_in(window_id).is_some() || !self.foreign_in(window_id).is_empty() {
            return;
        }
        if let Ok(look) = self.look_at(window_id) {
            answer["widgets"] = look.widgets;
        }
    }

    /// What has to be tried. `None` for what has no copy: a window that is written in Rust, a second view of
    /// another window, and an app that works with more than its own window.
    fn rehearsal_of(&mut self, change: &AppChange) -> Result<Option<Rehearsal>, OsError> {
        let AppChange { window_id, lua, is_new, .. } = change;
        // There are no threads and no folders in a web page.
        if cfg!(target_family = "wasm") {
            return Ok(None);
        }
        let (id, source, state, capabilities) = if *is_new {
            let app = (self.from_source)(window_id, lua)?;
            if app.code().is_none() {
                return Ok(None);
            }
            (window_id.clone(), lua.clone(), None, app.capabilities())
        } else {
            self.app(window_id).ok_or_else(|| OsError::UnknownWindow(window_id.into()))?;
            let Some(window) = self.windows.get(window_id) else { return Ok(None) };
            let Some(source) = self.source_of(window_id) else { return Ok(None) };
            if window.view_of.is_some() {
                return Ok(None);
            }
            let app = &window.app;
            (app.id().to_string(), source, Some(app.snapshot()), app.capabilities())
        };
        if !can_rehearse(&capabilities) {
            return Ok(None);
        }
        let mut names = BTreeSet::new();
        if capabilities.contains(&Capability::FsRead) {
            quoted(&source, &mut names);
            quoted(lua, &mut names);
            if let Some(state) = &state {
                texts(&state.model, &mut names);
            }
        }
        let files = self.copies_of(names);
        let folder = self.next_id();
        let folder = self.builds.rehearsal_folder(folder);
        let change = state.map(|state| (state, lua.clone()));
        Ok(Some(Rehearsal { id, source, change, files, folder }))
    }

    /// The files with these names, and what is in the folders with these names, as samples. Without
    /// anything private.
    fn copies_of(&self, names: BTreeSet<String>) -> Files {
        let mut paths = Vec::new();
        for name in names.into_iter().take(MAX_NAMES) {
            if self.workspace.folder(&name).is_ok() {
                let Ok(listed) = self.workspace.list(&name) else { continue };
                let entries = listed["entries"].as_array().into_iter().flatten();
                let files = entries.filter(|entry| entry["is_dir"] == false);
                let inside = files.filter_map(|entry| entry["name"].as_str());
                paths.extend(inside.take(MAX_FILES).map(|file| format!("{name}/{file}")));
            } else if self.workspace.exists(&name) {
                paths.push(name);
            }
        }
        let mut copies = Files::new();
        let mut bytes = 0;
        for path in paths {
            if copies.len() >= MAX_FILES || bytes >= MAX_BYTES {
                break;
            }
            if self.is_private_file(&path) {
                continue;
            }
            let text = self.workspace.read(&path).ok().filter(|it| it.len() <= MAX_FILE_BYTES);
            if let Some(text) = text {
                bytes += text.len();
                copies.insert(format!("{SAMPLES}{path}"), text);
            }
        }
        copies
    }
}

/// The short texts in quotes, one of which may be a file.
fn quoted(code: &str, names: &mut BTreeSet<String>) {
    for line in code.lines() {
        for quote in ['"', '\''] {
            names.extend(
                line.split(quote).skip(1).step_by(2).filter(|it| is_name(it)).map(String::from),
            );
        }
    }
}

/// The same in a model.
fn texts(value: &Value, names: &mut BTreeSet<String>) {
    match value {
        Value::String(text) if is_name(text) => {
            names.insert(text.clone());
        }
        Value::Array(items) => items.iter().for_each(|item| texts(item, names)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, names)),
        _ => {}
    }
}

fn is_name(text: &str) -> bool {
    let path = text.trim_end_matches('/');
    !path.is_empty() && path != "." && text.len() <= MAX_NAME && !text.contains('\n')
}

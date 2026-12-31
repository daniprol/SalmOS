//! `patch_window`: a change is tried in a copy first, see [`crate::builds::checks::rehearsal`]. What crashes there
//! never reaches the person, and the agent gets the error at once instead of believing that all is well.

use std::collections::BTreeSet;

use os_core::{Capability, OsError, ToolResult};
use serde_json::{Value, json};

use super::task::Wait;
use super::tools::Ran;
use crate::apps::AGENTS_ID;
use crate::builds::checks::rehearsal::{Rehearsal, Tried, can_rehearse, rehearse};
use crate::builds::code::{Files, SAMPLES};
use crate::builds::replace_once;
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

/// How often a change is refused that works but looks wrong. The checks can be wrong too.
const MAX_MISFITS: usize = 2;
/// Added to every refusal, because a model writes a whole app for longer than it thinks.
const REPAIR: &str = "Don't write all of it again: call `patch_window` with the part that is wrong in `old`, \
                      copied exactly, and what takes its place in `lua`. The rest of your code is kept";

/// Added when a window has a part of Mail in it.
const ABOUT_LETTERS: &str = "`parts` are windows of Mail in this window. Before you are done, look at them with `inspect_ui` and \
                           these ids, and help there: `sum_up`, and `write_draft` when somebody waits for an answer";

/// What `patch_window` wants.
#[derive(Clone)]
pub struct AppChange {
    pub run: String,
    pub window_id: String,
    pub lua: String,
    /// The part of the code that was refused before whose place `lua` takes.
    pub old: String,
    pub is_new: bool,
}

impl Runtime {
    pub(super) fn change_app(&mut self, change: AppChange) -> Result<Ran, String> {
        let change = self.repaired(change)?;
        let rehearsal = self.rehearsal_of(&change).map_err(|error| {
            let is_in_code = matches!(error, OsError::Lua(_));
            let problem = self.explain(error);
            if is_in_code { self.ask_for_repair(&change, &problem) } else { problem }
        })?;
        let Some((mut rehearsal, office)) = rehearsal else {
            return self.make_change(&change).map(Ran::Now);
        };
        let ticket = self.next_id();
        let fits = self.fits.clone();
        let code = self.agent_code(&change.window_id);
        let change = Box::new(change);
        self.jobs.spawn(
            move || {
                rehearsal.files.extend(texts_of(office));
                rehearse(&rehearsal, fits.as_ref())
            },
            move |tried| JobResult::AppTried { ticket, code, change, tried },
        );
        Ok(Ran::Later(ticket))
    }

    /// Remembers the code, so that the agent has to send only what is wrong in it.
    fn ask_for_repair(&mut self, change: &AppChange, problem: &str) -> String {
        if let Some(task) = self.harness.task(&change.run) {
            task.refused = Some(change.clone());
        }
        format!("{problem}\n{REPAIR}")
    }

    /// The whole change, when only a part of the code that was refused is new.
    fn repaired(&mut self, change: AppChange) -> Result<AppChange, String> {
        if change.old.is_empty() {
            return Ok(change);
        }
        let refused = self.harness.task(&change.run).and_then(|task| task.refused.clone());
        let refused = refused.ok_or(
            "`old` is only for code that was refused before, and there is none. Leave it out, and define again \
             what is different",
        )?;
        let lua = replace_once("your code", &refused.lua, &change.old, &change.lua);
        Ok(AppChange { lua: lua.map_err(|error| error.to_string())?, ..refused })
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
        let may_refuse = task.misfits < MAX_MISFITS;
        let result = match tried {
            // The checks themselves crashed, which says nothing about the app.
            Err(_) => self.make_change(change),
            Ok(Tried { crashes, .. }) if !crashes.is_empty() => {
                let problem = format!(
                    "nothing was changed. The code was tried in a copy of the app first, with every widget \
                     used once, and this went wrong there:\n- {}",
                    crashes.join("\n- ")
                );
                Err(self.ask_for_repair(change, &problem))
            }
            Ok(Tried { misfits, .. }) if !misfits.is_empty() && may_refuse => {
                if let Some(task) = self.harness.task(&change.run) {
                    task.misfits += 1;
                }
                let problem = format!(
                    "nothing was changed yet. The code works in a copy of the app, but this looks wrong \
                     there:\n- {}",
                    misfits.join("\n- ")
                );
                Err(self.ask_for_repair(change, &problem))
            }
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
        let AppChange { run, window_id, lua, is_new, .. } = change;
        let by = Author::run(run);
        let changed = if *is_new {
            self.open_app_from_source(by, window_id, lua)
        } else {
            self.patch_app(by, window_id, lua).map(|()| window_id.clone())
        };
        let id = changed.map_err(|error| self.explain(error))?;
        // It works now. Repairing it once more would open the same app twice.
        if let Some(task) = self.harness.task(run) {
            task.refused = None;
        }
        let mut answer = json!({ if *is_new { "opened" } else { "changed" }: id });
        self.add_look(&id, &mut answer);
        let mut parts = self.parts_in_view(&id);
        // The one that says how far the agent is has nothing for it to do.
        parts.retain(|part| self.windows.get(part).is_some_and(|it| it.app_id != AGENTS_ID));
        if *is_new && !parts.is_empty() {
            answer["parts"] = json!(parts);
            let app = self.windows.get(&id).map(|window| &window.app);
            if app.is_some_and(|app| app.capabilities().contains(&Capability::ShowMail)) {
                answer["note"] = json!(ABOUT_LETTERS);
            }
        }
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
    fn rehearsal_of(
        &mut self,
        change: &AppChange,
    ) -> Result<Option<(Rehearsal, Vec<OfficeFile>)>, OsError> {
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
        let (files, office) = self.copies_of(names);
        let folder = self.next_id();
        let folder = self.builds.rehearsal_folder(folder);
        let change = state.map(|state| (state, lua.clone()));
        Ok(Some((Rehearsal { id, source, change, files, folder }, office)))
    }

    /// The files with these names, and what is in the folders with these names, as samples. Without
    /// anything private. Excel and Word files are read later, because that takes time.
    fn copies_of(&self, names: BTreeSet<String>) -> (Files, Vec<OfficeFile>) {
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
        let (mut copies, mut office) = (Files::new(), Vec::new());
        let mut bytes = 0;
        for path in paths {
            if copies.len() + office.len() >= MAX_FILES || bytes >= MAX_BYTES {
                break;
            }
            if self.is_private_file(&path) {
                continue;
            }
            if self.has_format(&path) {
                if let Ok(read) = self.text_of(self.workspace.clone(), &path) {
                    office.push(OfficeFile { path, read: Box::new(read) });
                }
                continue;
            }
            if self.has_words_of_paper(&path) {
                if let Ok(read) = self.words_of_paper(&self.workspace, &path) {
                    office.push(OfficeFile { path, read: Box::new(read) });
                }
                continue;
            }
            let text = self.workspace.read(&path).ok().filter(|it| it.len() <= MAX_FILE_BYTES);
            if let Some(text) = text {
                bytes += text.len();
                copies.insert(format!("{SAMPLES}{path}"), text);
            }
        }
        (copies, office)
    }
}

/// An Excel or Word file or a PDF that a copy of the app needs. It gets the text, as `cmd.read_file` gives it to an app.
struct OfficeFile {
    path: String,
    read: Box<dyn FnOnce() -> Result<String, OsError> + Send>,
}

/// For a background thread. One that can't be read is left out.
fn texts_of(office: Vec<OfficeFile>) -> impl Iterator<Item = (String, String)> {
    office.into_iter().filter_map(|file| {
        let text = (file.read)().ok().filter(|it| it.len() <= MAX_FILE_BYTES)?;
        Some((format!("{SAMPLES}{}", file.path), text))
    })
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

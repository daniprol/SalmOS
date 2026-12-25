//! Remembers where content came from. A web page, the output of `curl` or the words of a guest can
//! try to give the agent orders, and an agent that has read some asks more, see
//! [`crate::permissions`].
//!
//! Such content stays foreign on its way through SalmOS: a file or a window that got some has a mark,
//! and whoever reads it has read something foreign. The marks last over a restart. What the person has
//! in their folder without a mark counts as theirs.

mod agent;
mod marks;

use std::cell::RefCell;

use os_core::{Actor, Capability, ChangeKind, Command, Message, OsError, Source};
use serde_json::{Value, json};

use crate::apps::{ACTIVITY_ID, AGENTS_ID, HISTORY_ID, SCHEDULE_ID};
use crate::effects::Request;
use crate::permissions::commands::{Origin, installs, origin};
use crate::runtime::Runtime;

pub(crate) use marks::{Marks, add_all};

/// Apps that show what the agents did, with the words that they have read.
const REPORTS: [&str; 4] = [ACTIVITY_ID, AGENTS_ID, HISTORY_ID, SCHEDULE_ID];
/// The name of the marks among the store's values.
const MARKS: &str = "foreign";

impl Runtime {
    pub(crate) fn load_marks(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(MARKS)?;
        self.marks = saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_marks(&mut self) {
        if let Err(error) = self.store.set_value(MARKS, &json!(self.marks)) {
            self.show_error("", error.to_string());
        }
    }

    pub(crate) fn mark_window(&mut self, window_id: &str, sources: &[Source]) {
        let Some(title) = self.app(window_id).map(|app| app.title().to_string()) else { return };
        if !sources.is_empty() && self.marks.add_window(window_id, &title, sources) {
            self.save_marks();
            // The person agreed before this was in the window.
            self.forget_grants_of_window(window_id);
        }
    }

    pub(crate) fn mark_files<'a>(
        &mut self,
        paths: impl IntoIterator<Item = &'a str>,
        sources: &[Source],
    ) {
        let mut is_new = false;
        for path in paths {
            is_new |= self.marks.add_file(&self.real_path(path), sources);
        }
        if is_new {
            self.save_marks();
        }
    }

    /// A link gives a file another name.
    fn real_path(&self, path: &str) -> String {
        self.workspace.real(path).unwrap_or_else(|| path.into())
    }

    /// What somebody who looks at a window reads that is foreign.
    pub(crate) fn foreign_in(&self, window_id: &str) -> Vec<Source> {
        let Some(app) = self.app(window_id) else { return Vec::new() };
        let mut sources = self.marks.of_window(window_id);
        if app.capabilities().contains(&Capability::Web) {
            let site = app.state_json()["page"]["url"].as_str().and_then(site_of);
            add_all(&mut sources, site.map(|site| Source::Page { site }).into_iter().collect());
        }
        let window = self.windows.get(window_id);
        if self.marks.reports && window.is_some_and(|it| REPORTS.contains(&it.app_id.as_str())) {
            sources.push(Source::Window { id: window_id.into(), title: app.title().into() });
        }
        sources
    }

    pub(crate) fn foreign_file(&self, path: &str) -> Vec<Source> {
        self.marks.of_file(&self.real_path(path))
    }

    /// Where the output of a command, or what it wrote, may be from. It is the command itself, or
    /// what is in the files that it names.
    fn foreign_of_command(&self, command: &str, is_own: impl Fn(Origin) -> bool) -> Vec<Source> {
        let named = RefCell::new(Vec::new());
        let is_in_reach = |path: &str| {
            let real = self.workspace.real(self.workspace.from_root(path));
            real.is_some_and(|real| {
                add_all(&mut named.borrow_mut(), self.marks.around(&real));
                true
            })
        };
        if is_own(origin(command, is_in_reach)) {
            return named.into_inner();
        }
        vec![Source::Command { command: command.into() }]
    }

    fn foreign_output(&self, command: &str) -> Vec<Source> {
        let is_own = |path: &str| {
            let real = self.workspace.real(self.workspace.from_root(path));
            real.is_some_and(|real| self.marks.around(&real).is_empty())
        };
        // Also when it only lists the names of files that have something foreign.
        if origin(command, is_own).output {
            return Vec::new();
        }
        self.foreign_of_command(command, |origin| origin.output)
    }

    /// An app gets the result of its command. The tools of the agent have their own way, see
    /// [`Runtime::foreign_from`].
    pub(crate) fn mark_reader(&mut self, request: &Request, result: &Value) {
        let window_id = &request.window_id;
        let sources = match &request.command {
            _ if request.ticket.is_some() => return,
            Command::RunShell { command, .. } => self.foreign_output(command),
            Command::ReadFile { path } => self.foreign_file(path),
            Command::FindFiles { .. } => {
                let found = result["found"].as_array().into_iter().flatten();
                let mut sources = Vec::new();
                for path in found.filter_map(|it| it["path"].as_str()) {
                    add_all(&mut sources, self.marks.of_file(path));
                }
                sources
            }
            // It has the texts of files and windows.
            Command::ReadChanges { .. } if self.marks != Marks::default() => {
                vec![Source::Window { id: window_id.clone(), title: self.title_of(window_id) }]
            }
            _ => return,
        };
        self.mark_window(window_id, &sources);
    }

    /// Something from this request is on its way to another window, or later to the same one.
    pub(crate) fn mark_target(&mut self, request: &Request, window_id: &str, payload: &Value) {
        if has_words(payload) {
            self.mark_window(window_id, &self.foreign_of(request));
        }
    }

    /// Where what a request writes or sends may be from, other than the person. An original app does
    /// what the person wants, but the text that it saves is still from where it came.
    fn foreign_of(&self, request: &Request) -> Vec<Source> {
        let mut sources = request.run().map_or(Vec::new(), |run| self.harness.foreign_of(run));
        // A window that is not the agent's own work only gave the conversation its name.
        if request.ticket.is_none() {
            add_all(&mut sources, self.foreign_in(&request.window_id));
        }
        sources
    }

    /// Why the person has to be asked, when an agent or its code wants this and not they
    /// themselves: what is foreign and what they didn't say is fine.
    pub(crate) fn foreign_for_agent(&self, request: &Request) -> Vec<Source> {
        if request.is_for_person() != Some(false) {
            return Vec::new();
        }
        let mut sources = self.foreign_of(request);
        sources.retain(|source| !self.harness.trusts(request.run(), source));
        sources
    }

    /// Follows foreign content into the files that a request changed.
    pub(crate) fn mark_changed_files(&mut self, request: &Request, change: &ChangeKind) {
        let mut sources = self.foreign_of(request);
        let mut is_install = false;
        match &request.command {
            Command::WriteFile { .. } => {}
            // The file is gone, but the folder that it was in can still be a link.
            Command::RenamePath { path, .. } => sources = self.marks.around(&self.real_path(path)),
            Command::RunShell { command, .. } => {
                add_all(&mut sources, self.foreign_of_command(command, |origin| origin.files));
                is_install = installs(command);
            }
            _ => return,
        }
        if sources.is_empty() {
            return;
        }
        match change {
            ChangeKind::FileWritten { path, .. } => self.mark_files([path.as_str()], &sources),
            ChangeKind::FileRenamed { new_path, .. } => {
                self.mark_files([new_path.as_str()], &sources);
            }
            ChangeKind::FilesChanged { files, missed, made_folders, .. } => {
                let files = files.iter().map(|file| &file.path).chain(missed);
                // The list of what a project needs is still the person's own, the packages are not.
                let files = files.filter(|_| !is_install);
                self.mark_files(made_folders.iter().chain(files).map(String::as_str), &sources);
            }
            _ => {}
        }
    }

    /// A new window has an app from the drawer.
    pub(crate) fn mark_opened(&mut self, app_id: &str, window_id: &str) {
        self.mark_window(window_id, &self.marks.of_app(app_id));
    }

    /// The person keeps the app of a window in the drawer.
    pub(crate) fn mark_kept(&mut self, window_id: &str, app_id: &str) {
        if self.marks.keep_app(window_id, app_id) {
            self.save_marks();
        }
    }

    /// Somebody at another computer wrote something into a window, or code with foreign content did.
    pub(crate) fn mark_written(&mut self, message: &Message) {
        let sources = match &message.actor {
            Actor::Remote(name) => vec![Source::Guest { name: name.clone() }],
            Actor::Agent(name) => self.marks.of_window(name),
            Actor::Human | Actor::System => return,
        };
        if has_words(&message.payload) {
            self.mark_window(&message.window_id, &sources);
        }
    }
}

/// `a.example` for `https://a.example/b`.
fn site_of(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let site = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    (!url.is_empty()).then(|| if site.is_empty() { url.into() } else { site.into() })
}

/// Whether a message can carry a text, and not only say what somebody clicked on, such as
/// `{ "arg": "3" }`.
fn has_words(payload: &Value) -> bool {
    const LONGEST_ID: usize = 20;
    match payload {
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => items.iter().any(has_words),
        Value::Object(fields) => fields.iter().any(|(name, value)| {
            let is_id = value.as_str().is_some_and(|text| text.len() <= LONGEST_ID);
            has_words(value) && !(name == "arg" && is_id)
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests;

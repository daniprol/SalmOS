//! Remembers where content came from. A web page, the output of `curl` or the words of a guest can
//! try to give the agent orders, and an agent that has read some asks more, see
//! [`crate::permissions`].
//!
//! Such content stays foreign on its way through SalmOS: a file or a window that got some has a mark,
//! and whoever reads it has read something foreign. The marks last over a restart. What the person has
//! in their folder without a mark counts as theirs.

use std::collections::BTreeSet;
use std::path::{Component, Path};

use os_core::agent::FsOp;
use os_core::{
    Actor, Capability, ChangeKind, Command, Message, OsError, Source, ToolCall, ToolResult,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::effects::Request;
use crate::permissions::commands::{Origin, installs, origin};
use crate::runtime::Runtime;

/// The name of the marks among the store's values.
const MARKS: &str = "foreign";

/// Where foreign content went.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Marks {
    /// Paths of files and folders. A mark never goes away, because Undo can bring back what was in a
    /// file.
    files: BTreeSet<String>,
    /// The ids of windows. No other window ever gets the same one.
    windows: BTreeSet<String>,
}

impl Marks {
    /// Whether a file, or the folder that it is in, has a mark.
    fn has(&self, path: &str) -> bool {
        let path = plain(path);
        self.files.iter().any(|mark| Path::new(&path).starts_with(mark))
    }

    /// The same, or something in this folder has one.
    fn touches(&self, path: &str) -> bool {
        let folder = plain(path);
        self.has(path) || self.files.iter().any(|mark| Path::new(mark).starts_with(&folder))
    }
}

/// Without the parts that say nothing: `a/b` for `./a//b`. The workspace itself is empty.
fn plain(path: &str) -> String {
    let names = Path::new(path).components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy()),
        _ => None,
    });
    names.collect::<Vec<_>>().join("/")
}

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

    pub(crate) fn mark_window(&mut self, window_id: &str) {
        if self.app(window_id).is_some() && self.marks.windows.insert(window_id.into()) {
            self.save_marks();
        }
    }

    fn mark_files<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        let mut is_new = false;
        for path in paths {
            is_new |= !self.marks.has(path) && self.marks.files.insert(plain(path));
        }
        if is_new {
            self.save_marks();
        }
    }

    /// What somebody who looks at a window reads that is foreign.
    pub(crate) fn foreign_in(&self, window_id: &str) -> Option<Source> {
        let app = self.app(window_id)?;
        if app.capabilities().contains(&Capability::Web) {
            let state = app.state_json();
            if let Some(site) = state["page"]["url"].as_str().and_then(site_of) {
                return Some(Source::Page { site });
            }
        }
        let is_marked = self.marks.windows.contains(window_id);
        is_marked.then(|| Source::Window { title: app.title().into() })
    }

    fn foreign_file(&self, path: &str) -> Option<Source> {
        let real = self.workspace.real(path).unwrap_or_default();
        let is_marked = self.marks.has(path) || self.marks.has(&real);
        is_marked.then(|| Source::File { path: path.into() })
    }

    fn origin_of(&self, command: &str) -> Origin {
        origin(command, |path| {
            self.workspace
                .real(path)
                .is_some_and(|real| !self.marks.touches(path) && !self.marks.touches(&real))
        })
    }

    /// What the agent reads in the result of a tool call that is foreign. Takes out the messages of
    /// an installation that worked: nobody needs them, and packages can write anything there.
    pub(crate) fn foreign_from(&self, call: &ToolCall, result: &mut ToolResult) -> Option<Source> {
        match call {
            ToolCall::InspectUi { window_id: Some(id) } => self.foreign_in(id),
            ToolCall::SendMessage { window_id, .. } => self.foreign_in(window_id),
            ToolCall::FsOps { op: FsOp::Read, path, .. } if result.ok => self.foreign_file(path),
            ToolCall::RunCommand { command } if result.ok => {
                let output = &mut result.output;
                if output["code"] == 0 && installs(command) {
                    (output["stdout"], output["stderr"]) = (json!("installed"), json!(""));
                    return None;
                }
                let is_empty = |name: &str| output[name].as_str().is_none_or(str::is_empty);
                let is_silent = is_empty("stdout") && is_empty("stderr");
                (!is_silent && !self.origin_of(command).output)
                    .then(|| Source::Command { command: command.clone() })
            }
            _ => None,
        }
    }

    /// The agent has read something foreign and now did this, so a part of it may be there too.
    pub(crate) fn spread(&mut self, call: &ToolCall, result: &ToolResult) {
        let window_id = match call {
            ToolCall::PatchWindow { window_id, .. } => window_id,
            ToolCall::SendMessage { window_id, payload, .. }
            | ToolCall::ScheduleEvent { window_id, payload, .. }
                if has_words(payload) =>
            {
                window_id
            }
            _ => return,
        };
        let opened = result.output["opened"].as_str();
        self.mark_window(opened.unwrap_or(window_id));
    }

    /// An app gets the result of its command. The agent's tools have their own way: `foreign_from`.
    pub(crate) fn mark_reader(&mut self, request: &Request, result: &Value) {
        let is_foreign = match &request.command {
            _ if request.ticket.is_some() => false,
            Command::RunShell { command, .. } => !self.origin_of(command).output,
            Command::ReadFile { path } => self.foreign_file(path).is_some(),
            Command::FindFiles { .. } => result["found"].as_array().is_some_and(|found| {
                found.iter().any(|it| it["path"].as_str().is_some_and(|path| self.marks.has(path)))
            }),
            _ => false,
        };
        if is_foreign {
            self.mark_window(&request.window_id);
        }
    }

    /// Something from this request is on its way to another window, or later to the same one.
    pub(crate) fn mark_target(&mut self, request: &Request, window_id: &str, payload: &Value) {
        if self.carries_foreign(request) && has_words(payload) {
            self.mark_window(window_id);
        }
    }

    /// Whether what a request writes or sends may be foreign. An original app does what the person
    /// wants, but the text that it saves is still from where it came.
    pub(crate) fn carries_foreign(&self, request: &Request) -> bool {
        !self.foreign_of(request).is_empty()
    }

    /// What it may be, without what the person said is fine.
    pub(crate) fn foreign_of(&self, request: &Request) -> Vec<Source> {
        // A window that is not the agent's own work only gave the conversation its name.
        let window = self.foreign_in(&request.window_id).filter(|_| request.ticket.is_none());
        let mut sources = window.into_iter().collect();
        self.add_foreign_of_run(request, &mut sources);
        sources
    }

    /// The same, when an agent or its code wants it and not the person.
    pub(crate) fn foreign_for_agent(&self, request: &Request) -> Vec<Source> {
        let is_agent = matches!(request.acting_as(), Actor::Agent(_));
        if is_agent { self.foreign_of(request) } else { Vec::new() }
    }

    /// Until runs carry what they have read, there is nothing to add.
    fn add_foreign_of_run(&self, _request: &Request, _sources: &mut Vec<Source>) {}

    /// Follows foreign content into the files that a request changed.
    pub(crate) fn mark_changed_files(&mut self, request: &Request, change: &ChangeKind) {
        let is_foreign = match &request.command {
            Command::WriteFile { .. } => self.carries_foreign(request),
            Command::RenamePath { path, .. } => self.marks.touches(path),
            Command::RunShell { command, .. } => {
                self.carries_foreign(request) || !self.origin_of(command).files
            }
            _ => false,
        };
        if !is_foreign {
            return;
        }
        match change {
            ChangeKind::FileWritten { path, .. } => self.mark_files([path.as_str()]),
            ChangeKind::FileRenamed { new_path, .. } => self.mark_files([new_path.as_str()]),
            ChangeKind::FilesChanged { files, missed, made_folders, .. } => {
                let files = files.iter().map(|file| &file.path);
                let paths = made_folders.iter().chain(files).chain(missed).map(String::as_str);
                let paths: Vec<_> = paths.collect();
                // Without copies nobody knows which files it changed.
                self.mark_files(if paths.is_empty() { vec![""] } else { paths });
            }
            _ => {}
        }
    }

    /// Somebody at another computer wrote something into a window, or code with foreign content did.
    pub(crate) fn mark_written(&mut self, message: &Message) {
        let is_foreign = match &message.actor {
            Actor::Remote(_) => true,
            Actor::Agent(name) => self.marks.windows.contains(name),
            Actor::Human | Actor::System => false,
        };
        if is_foreign && has_words(&message.payload) {
            self.mark_window(&message.window_id);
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

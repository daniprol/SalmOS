//! Remembers where content came from. A web page, the output of `curl` or the words of a guest can
//! try to give the agent orders, and an agent that has read some asks more, see
//! [`crate::permissions`].
//!
//! Such content stays foreign on its way through SalmOS: a file or a window that got some has a mark,
//! and whoever reads it has read something foreign. The marks last over a restart. What the person has
//! in their folder without a mark counts as theirs.

use std::collections::BTreeSet;
use std::path::{Component, Path};

use os_core::{Actor, Capability, ChangeKind, Command, Message, OsError, Source};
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
    /// The ids of apps in the drawer.
    #[serde(default)]
    apps: BTreeSet<String>,
}

impl Marks {
    /// Whether a file, or the folder that it is in, has a mark.
    fn has(&self, path: &str) -> bool {
        let path = plain(path);
        self.files.iter().any(|mark| Path::new(&path).starts_with(mark))
    }

    /// The same, or something in this folder has one. Installed packages don't count, because nobody
    /// means them when they look at the folder around them.
    fn touches(&self, path: &str) -> bool {
        const PACKAGES: [&str; 4] = [".venv", "node_modules", "target", "vendor"];
        let folder = plain(path);
        let is_in = |mark: &&String| Path::new(mark).starts_with(&folder);
        let is_package = |mark: &String| mark.split('/').any(|name| PACKAGES.contains(&name));
        self.has(path) || self.files.iter().filter(is_in).any(|mark| !is_package(mark))
    }
}

/// Without the parts that say nothing: `a/b` for `./A//b`. The workspace itself is empty. Some disks
/// don't know upper and lower case apart, and there it would be the same file.
fn plain(path: &str) -> String {
    let names = Path::new(path).components().filter_map(|part| match part {
        Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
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
            // A link gives a file another name.
            let real = self.workspace.real(path).unwrap_or_else(|| path.into());
            is_new |= !self.marks.has(&real) && self.marks.files.insert(plain(&real));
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
        let real = self.workspace.real(path).unwrap_or_else(|| path.into());
        self.marks.has(&real).then(|| Source::File { path: path.into() })
    }

    fn origin_of(&self, command: &str) -> Origin {
        origin(command, |path| {
            let real = self.workspace.real(self.workspace.from_root(path));
            real.is_some_and(|real| !self.marks.touches(&real))
        })
    }

    /// An app gets the result of its command.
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
        if request.is_for_person() == Some(false) { self.foreign_of(request) } else { Vec::new() }
    }

    /// Until runs carry what they have read, there is nothing to add.
    fn add_foreign_of_run(&self, _request: &Request, _sources: &mut Vec<Source>) {}

    /// Follows foreign content into the files that a request changed.
    pub(crate) fn mark_changed_files(&mut self, request: &Request, change: &ChangeKind) {
        let is_foreign = match &request.command {
            Command::WriteFile { .. } => self.carries_foreign(request),
            // The file is gone, but the folder that it was in can still be a link.
            Command::RenamePath { path, .. } => {
                let real = self.workspace.real(path).unwrap_or_else(|| path.clone());
                self.marks.touches(&real)
            }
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
                let files = files.iter().map(|file| &file.path).chain(missed);
                // The list of what a project needs is still the person's own, the packages are not.
                let is_install = matches!(&request.command,
                    Command::RunShell { command, .. } if installs(command));
                let files = files.filter(|_| !is_install);
                self.mark_files(made_folders.iter().chain(files).map(String::as_str));
            }
            _ => {}
        }
    }

    /// A new window has an app from the drawer.
    pub(crate) fn mark_opened(&mut self, app_id: &str, window_id: &str) {
        if self.marks.apps.contains(app_id) {
            self.mark_window(window_id);
        }
    }

    /// The person keeps the app of a window in the drawer.
    pub(crate) fn mark_kept(&mut self, window_id: &str, app_id: &str) {
        if self.marks.windows.contains(window_id) && self.marks.apps.insert(app_id.into()) {
            self.save_marks();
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

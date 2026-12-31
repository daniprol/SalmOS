//! Remembers where content came from. A web page, the output of `curl` or the words of a guest can
//! try to give the agent orders, and an agent that has read some asks more, see
//! [`crate::permissions`].
//!
//! Such content stays foreign on its way through SalmOS: a file or a window that got some has a mark,
//! and whoever reads it has read something foreign. The marks last over a restart. What the person has
//! in their folder without a mark counts as theirs.

mod agent;
mod files;
mod marks;

use os_core::{Actor, Capability, Command, Message, OsError, Source};
use serde_json::{Value, json};

use crate::apps::{ACTIVITY_ID, AGENTS_ID, DRAWER_ID, HISTORY_ID, SCHEDULE_ID};
use crate::effects::{Request, site_in};
use crate::history::Author;
use crate::permissions::HINT_NAME;
use crate::runtime::Runtime;

pub(crate) use marks::{Marks, PACKAGES, add_all};

/// Apps that show what the agents did, with the words that they have read.
const REPORTS: [&str; 4] = [ACTIVITY_ID, AGENTS_ID, HISTORY_ID, SCHEDULE_ID];
/// The name of the marks among the store's values.
const MARKS: &str = "foreign";
/// These messages of the OS make something that has no mark yet. So they say themselves where their
/// words are from, also when they come from a timer.
const CARRIERS: [&str; 2] = ["os.open", "os.schedule"];
const CARRIED: &str = "foreign";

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
        if sources.is_empty() {
            return;
        }
        if let Some(main) = self.main_of(window_id) {
            self.mark_window(&main, sources);
        }
        if self.marks.add_window(window_id, &title, sources) {
            self.save_marks();
        }
        // The person agreed before this was in the window.
        self.forget_grants_of_window(window_id, sources);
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
        let mut sources = self.foreign_to_keep(window_id);
        let app = self.app(window_id).filter(|it| it.capabilities().contains(&Capability::Chat));
        if let Some(app) = app {
            // What an agent can see there is only what strangers say, and there is more all the time.
            sources.push(Source::service(app.title(), &app.state_json().to_string()));
        }
        sources
    }

    /// The same without what is only in the window for a moment.
    pub(crate) fn foreign_to_keep(&self, window_id: &str) -> Vec<Source> {
        let Some(app) = self.app(window_id) else { return Vec::new() };
        let mut sources = self.marks.of_window(window_id);
        if let Some(main) = self.main_of(window_id) {
            add_all(&mut sources, self.marks.of_window(&main));
        }
        if app.capabilities().contains(&Capability::Web) {
            let site = app.state_json()["page"]["url"].as_str().and_then(site_of);
            add_all(&mut sources, site.map(|site| Source::Page { site }).into_iter().collect());
        }
        if app.capabilities().contains(&Capability::Mail) {
            // Trust in what is there now is no trust in the next letter.
            sources.push(Source::service("Mail", &app.state_json().to_string()));
        }
        let window = self.windows.get(window_id);
        if window.is_some_and(|it| it.app_id == DRAWER_ID) {
            // The names of shared apps and skills, and the code of one that the person is looking at.
            for app in self.drawer.apps() {
                add_all(&mut sources, self.marks.of_app(&app.info.id));
            }
            for skill in self.skill_shelf.skills() {
                add_all(&mut sources, skill.foreign.clone());
            }
            add_all(&mut sources, carried(&app.state_json()["skills"]));
            add_all(&mut sources, carried(&app.state_json()["importing"]));
            add_all(&mut sources, carried(&app.state_json()["agora"]));
            add_all(&mut sources, carried(&app.state_json()["connections"]));
        }
        if self.marks.reports && window.is_some_and(|it| REPORTS.contains(&it.app_id.as_str())) {
            sources.push(Source::Window { id: window_id.into(), title: app.title().into() });
        }
        sources
    }

    /// An app gets the result of its command. The tools of the agent have their own way, see
    /// [`Runtime::foreign_from`].
    pub(crate) fn mark_reader(&mut self, request: &Request, result: &Value) {
        let window_id = &request.window_id;
        let sources = match &request.command {
            _ if request.ticket.is_some() => return,
            Command::RunShell { command, .. } => self.foreign_output(command),
            Command::ReadFile { path, .. } => self.foreign_words(path),
            Command::OpenDocument { path } => self.foreign_file(path),
            Command::Compute { files, .. } => {
                let mut sources = Vec::new();
                for path in files {
                    add_all(&mut sources, self.foreign_file(path));
                }
                sources
            }
            Command::FindFiles { .. } => {
                let found = result["found"].as_array().into_iter().flatten();
                let mut sources = Vec::new();
                for path in found.filter_map(|it| it["path"].as_str()) {
                    add_all(&mut sources, self.marks.of_file(path));
                }
                sources
            }
            Command::Fetch { .. } => {
                let site = site_in(&request.command);
                site.map(|site| Source::Page { site }).into_iter().collect()
            }
            // It has the texts of files and windows.
            Command::ReadChanges { .. } if self.marks != Marks::default() => {
                vec![Source::Window { id: window_id.clone(), title: self.title_of(window_id) }]
            }
            // `mark_answer` does it, for an error too.
            _ => return,
        };
        self.mark_window(window_id, &sources);
    }

    /// Something from this request is on its way to another window, or later to the same one.
    pub(crate) fn mark_target(
        &mut self,
        request: &Request,
        window_id: &str,
        msg_type: &str,
        payload: &mut Value,
    ) {
        if !has_words(payload) {
            return;
        }
        let sources = self.foreign_of(request);
        if CARRIERS.contains(&msg_type) && !sources.is_empty() && payload.is_object() {
            payload[CARRIED] = json!(sources);
        }
        self.mark_window(window_id, &sources);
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
        match &request.command {
            // The gate asks before every change at a service anyway.
            Command::UseService { tool, .. } if self.is_from(tool, &sources) => Vec::new(),
            Command::AskPeople { people, .. } if self.is_from_people(people, &sources) => {
                Vec::new()
            }
            // It saw only the question and what the person chose for this contact.
            Command::AnswerPerson { .. } => Vec::new(),
            _ => sources,
        }
    }

    /// Who gives the agent work through an app, when it is not the person: a guest, or code that
    /// an agent wrote.
    pub(crate) fn asker(&self, request: &Request) -> Option<Source> {
        if request.is_for_person() != Some(false) {
            return None;
        }
        let began = request.step.as_ref().map(|step| &step.actor);
        Some(match (&request.actor, began) {
            (Actor::Remote(name), _) | (Actor::System, Some(Actor::Remote(name))) => {
                Source::Guest { name: name.clone() }
            }
            _ => {
                let id = request.window_id.clone();
                Source::Window { title: self.title_of(&id), id }
            }
        })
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

    /// The person installs an app that an agent built, or an app remembers something that is from
    /// elsewhere.
    pub(crate) fn mark_app(&mut self, app_id: &str, sources: &[Source]) {
        if self.marks.add_app(app_id, sources) {
            self.save_marks();
        }
    }

    /// An agent wrote code for a window.
    pub(crate) fn mark_code(&mut self, by: &Author, window_id: &str) {
        let run = by.run.as_deref();
        let sources = run.map_or(Vec::new(), |run| self.harness.foreign_of(run));
        self.mark_window(window_id, &sources);
    }

    /// A window gets a message with something that is not from the person. `run` is what an agent
    /// sends it for.
    pub(crate) fn mark_written(&mut self, message: &Message, run: Option<&str>) {
        if !has_words(&message.payload) {
            return;
        }
        let mut sources = run.map_or(Vec::new(), |run| self.harness.foreign_of(run));
        match &message.actor {
            Actor::Remote(name) => sources.push(Source::Guest { name: name.clone() }),
            Actor::Agent(name) if name == HINT_NAME => {
                sources.push(Source::suggestion(&message.payload.to_string()));
            }
            Actor::Agent(name) => {
                add_all(&mut sources, self.marks.of_window(name));
            }
            Actor::Human | Actor::Device(_) | Actor::System => {}
        }
        self.mark_window(&message.window_id, &sources);
    }
}

/// Whose words a request is, when they are not the person's.
pub(crate) fn asked_by(actor: &Actor, words: &str) -> Vec<Source> {
    match actor {
        Actor::Remote(name) => vec![Source::Guest { name: name.clone() }],
        // The person saw only the label of the suggestion.
        Actor::Agent(_) => vec![Source::suggestion(words)],
        Actor::Human | Actor::Device(_) | Actor::System => Vec::new(),
    }
}

/// Where the words of a message of the OS are from, see [`CARRIERS`]. Whoever writes this without a
/// reason only gets more questions.
pub(crate) fn carried(payload: &Value) -> Vec<Source> {
    serde_json::from_value(payload[CARRIED].clone()).unwrap_or_default()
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

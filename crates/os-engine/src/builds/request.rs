//! What starts an agent on a build: a request of the person, or `start_build` of an agent that talks
//! with them. The work has a conversation of its own, so everybody else can go on meanwhile.

use os_core::{BuildState, Command, Message, OsError, Source, ToolCall};
use serde_json::{Value, json};

use super::agent::MAX_TURNS;
use super::code::{Files, SAMPLES, in_parts};
use super::task::first_words;
use crate::harness::AgentPrompt;
use crate::origin::{add_all, asked_by};
use crate::runtime::Runtime;

/// The conversation about the build `trips` is `build:trips`.
const CONVERSATION: &str = "build:";

/// What a build begins with.
pub(super) struct Order {
    pub name: String,
    pub goal: String,
    /// The saved app that it makes a new version of.
    pub app: Option<String>,
    pub files: Files,
    /// The finished task that the app does again.
    pub from_run: Option<String>,
    pub foreign: Vec<Source>,
}

/// The build that a conversation is about.
pub(crate) fn build_of(conversation: &str) -> Option<&str> {
    conversation.strip_prefix(CONVERSATION)
}

impl Runtime {
    /// `os.build`: the person wants a new app, or a new version of a saved one. With `run` it does again
    /// what that finished task did, and `goal` is only what they add to it.
    pub(crate) fn request_build(&mut self, message: &Message) -> Result<(), OsError> {
        let goal = message.text("goal").or_else(|| message.text("value")).map(str::trim);
        let goal = goal.filter(|goal| !goal.is_empty());
        if let Some(run) = message.text("run") {
            return self.build_from_task(message, run, goal);
        }
        let goal = goal.ok_or_else(|| OsError::Invalid("the message needs `goal`".into()))?;
        let app = message.text("app").map(String::from);
        // Without a name, a new version has that of its app.
        let usual = if app.is_some() { String::new() } else { first_words(goal) };
        let name = message.text("name").map_or(usual, String::from);
        let foreign = asked_by(&message.actor, goal);
        let (goal, files) = (goal.into(), Files::new());
        self.begin_build(Order { name, goal, app, files, from_run: None, foreign }).map(drop)
    }

    /// The tool `start_build`. The agent that calls it doesn't wait for the app. What it has read may
    /// be in its words, so the new agent has read it too.
    pub(crate) fn start_build_tool(
        &mut self,
        run: &str,
        call: &ToolCall,
    ) -> Result<Value, OsError> {
        let ToolCall::StartBuild { name, goal, app, samples } = call else {
            return Err(OsError::Invalid("this call starts no build".into()));
        };
        let mut foreign = self.harness.foreign_of(run);
        let mut copies = Files::new();
        for path in samples {
            if self
                .workspace
                .reach(&Command::ReadFile { path: path.clone(), lines: None })
                .is_private
            {
                return Err(OsError::Denied(format!(
                    "`{path}` is private, so it can't be a sample. Say in `goal` what is in such a \
                     file, and the agent makes one up"
                )));
            }
            copies.insert(format!("{SAMPLES}{path}"), self.workspace.read(path)?);
            add_all(&mut foreign, self.foreign_file(path));
        }
        let id = self.begin_build(Order {
            name: name.clone(),
            goal: goal.clone(),
            app: app.clone(),
            files: copies,
            from_run: None,
            foreign,
        })?;
        Ok(json!({
            "build": id,
            "note": "an agent works on it now, in the background. The person sees it in the app \
                     Agents, under Builds, and only they can install it",
        }))
    }

    pub(super) fn begin_build(&mut self, order: Order) -> Result<String, OsError> {
        if !self.has_agent() {
            return Err(OsError::Invalid(
                "no agent is connected. Choose one in Settings, on the page Agent".into(),
            ));
        }
        let Order { name, goal, app, files, from_run, foreign } = order;
        let id = self.start_build(&name, &goal, app.as_deref())?;
        let started = self
            .give_build_files(&id, &files, from_run)
            .and_then(|()| self.ask_builder(&id, &goal, None, foreign));
        if started.is_err() {
            // Nobody works on it, and nobody could tell it to go on.
            self.builds.remove(&id)?;
        }
        started.map(|()| id)
    }

    /// `os.change_build`: the person wants something else, or wants the agent to go on.
    pub(crate) fn change_build(&mut self, message: &Message) -> Result<(), OsError> {
        let id = crate::desktop::text(message, "build")?;
        let prompt = message.text("prompt").map(str::trim).filter(|prompt| !prompt.is_empty());
        let prompt = prompt.ok_or_else(|| OsError::Invalid("the message needs `prompt`".into()))?;
        self.go_on_with_build(id, prompt, None, Vec::new())
    }

    /// `os.ask` where the answer is a change of a build: in a window in which the person tries an app,
    /// or in the conversation of a build itself. Returns false for any other window.
    pub(crate) fn ask_about_build(
        &mut self,
        message: &Message,
        prompt: &str,
    ) -> Result<bool, OsError> {
        let id = &message.window_id;
        let is_person = message.actor.is_owner();
        match build_of(id) {
            Some(build) if is_person => self.go_on_with_build(build, prompt, None, Vec::new())?,
            Some(_) => {
                let problem = "only the person at this computer can change a build";
                return Err(OsError::Denied(problem.into()));
            }
            None if self.is_trial(id) && is_person => self.change_tried_build(id, prompt, None)?,
            None => return Ok(false),
        }
        Ok(true)
    }

    /// The person asks for something, or for a repair, while they try an app. `error` is what the
    /// window shows.
    pub(crate) fn change_tried_build(
        &mut self,
        window_id: &str,
        prompt: &str,
        error: Option<String>,
    ) -> Result<(), OsError> {
        let window = self.windows.find_mut(window_id)?;
        let trial = window.trial.as_ref().map(|trial| trial.build.clone());
        let id = trial.ok_or_else(|| OsError::Invalid("this window is no trial".into()))?;
        let files = &self.builds.get(&id)?.files;
        let error = error.map(|error| in_parts(files, &id, &error));
        // The error can have words of the data in the window.
        let seen = if error.is_some() { self.foreign_in(window_id) } else { Vec::new() };
        self.go_on_with_build(&id, prompt, error, seen)
    }

    fn go_on_with_build(
        &mut self,
        id: &str,
        prompt: &str,
        input: Option<String>,
        seen: Vec<Source>,
    ) -> Result<(), OsError> {
        if self.builds.get(id)?.build.state == BuildState::Working {
            return Err(OsError::Invalid("the agent still works on it. Stop it first".into()));
        }
        if !self.has_agent() {
            return Err(OsError::Invalid("no agent is connected".into()));
        }
        self.set_build_state(id, BuildState::Working)?;
        self.builds.set_refused(id, false);
        let mut foreign = self.builds.get(id)?.build.foreign.clone();
        add_all(&mut foreign, seen);
        self.ask_builder(id, prompt, input, foreign)
    }

    fn ask_builder(
        &mut self,
        id: &str,
        prompt: &str,
        input: Option<String>,
        foreign: Vec<Source>,
    ) -> Result<(), OsError> {
        let run = self.ask_agent(
            AgentPrompt {
                window_id: format!("{CONVERSATION}{id}"),
                prompt: prompt.into(),
                input,
                by_person: true,
                foreign,
                max_turns: Some(MAX_TURNS),
                ..AgentPrompt::default()
            },
            false,
        )?;
        self.note_foreign(id, &run)?;
        self.set_build_run(id, Some(run))
    }

    /// The build keeps what its agents have read. Whoever installs it gets a mark on the app.
    pub(super) fn note_foreign(&mut self, id: &str, run: &str) -> Result<(), OsError> {
        let sources = self.harness.foreign_of(run);
        let now = self.build_changes();
        self.builds.change(id, now, |build| {
            add_all(&mut build.foreign, sources);
        })
    }
}

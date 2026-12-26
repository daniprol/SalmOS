//! What starts an agent on a build: a request of the person, or `start_build` of an agent that talks
//! with them. The work has a conversation of its own, so everybody else can go on meanwhile.

use os_core::{Actor, BuildState, Command, Message, OsError, Source, ToolCall};
use serde_json::{Value, json};

use super::agent::MAX_TURNS;
use super::code::{Files, SAMPLES, in_parts};
use crate::harness::AgentPrompt;
use crate::origin::{add_all, asked_by};
use crate::runtime::Runtime;

/// The conversation about the build `trips` is `build:trips`.
const CONVERSATION: &str = "build:";
/// How many words of a goal are the name of an app that has none yet.
const NAME_WORDS: usize = 4;

/// The build that a conversation is about.
pub(crate) fn build_of(conversation: &str) -> Option<&str> {
    conversation.strip_prefix(CONVERSATION)
}

impl Runtime {
    /// `os.build`: the person wants a new app, or a new version of a saved one.
    pub(crate) fn request_build(&mut self, message: &Message) -> Result<(), OsError> {
        let goal = message.text("goal").or_else(|| message.text("value")).map(str::trim);
        let goal = goal.filter(|goal| !goal.is_empty());
        let goal = goal.ok_or_else(|| OsError::Invalid("the message needs `goal`".into()))?;
        let app = message.text("app");
        let words: Vec<&str> = goal.split_whitespace().take(NAME_WORDS).collect();
        // Without a name, a new version has that of its app.
        let usual = if app.is_some() { String::new() } else { words.join(" ") };
        let name = message.text("name").map_or(usual, String::from);
        let foreign = asked_by(&message.actor, goal);
        self.begin_build(&name, goal, app, Files::new(), foreign).map(drop)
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
            if self.workspace.reach(&Command::ReadFile { path: path.clone() }).is_private {
                return Err(OsError::Denied(format!(
                    "`{path}` is private, so it can't be a sample. Say in `goal` what is in such a \
                     file, and the agent makes one up"
                )));
            }
            copies.insert(format!("{SAMPLES}{path}"), self.workspace.read(path)?);
            add_all(&mut foreign, self.foreign_file(path));
        }
        let id = self.begin_build(name, goal, app.as_deref(), copies, foreign)?;
        Ok(json!({
            "build": id,
            "note": "an agent works on it now, in the background. The person sees it in the app \
                     Agents, under Builds, and only they can install it",
        }))
    }

    fn begin_build(
        &mut self,
        name: &str,
        goal: &str,
        app: Option<&str>,
        samples: Files,
        foreign: Vec<Source>,
    ) -> Result<String, OsError> {
        if !self.has_agent() {
            return Err(OsError::Invalid(
                "no agent is connected. Choose one in Settings, on the page Agent".into(),
            ));
        }
        let id = self.start_build(name, goal, app)?;
        let mut samples = samples.iter();
        let started = samples
            .try_for_each(|(path, text)| self.write_build_file(&id, path, text))
            .and_then(|()| self.ask_builder(&id, goal, None, foreign));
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
        let is_person = message.actor == Actor::Human;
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

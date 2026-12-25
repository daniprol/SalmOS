//! What starts an agent on a build: a request of the person, or `start_build` of an agent that talks
//! with them. The work has a conversation of its own, so everybody else can go on meanwhile.

use os_core::{BuildState, Message, OsError, ToolCall};
use serde_json::{Value, json};

use super::code::SAMPLES;
use crate::harness::AgentPrompt;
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
        let words: Vec<&str> = goal.split_whitespace().take(NAME_WORDS).collect();
        let name = message.text("name").map_or_else(|| words.join(" "), String::from);
        self.begin_build(&name, goal, message.text("app"), &[]).map(drop)
    }

    /// The tool `start_build`. The agent that calls it doesn't wait for the app.
    pub(crate) fn start_build_tool(&mut self, call: &ToolCall) -> Result<Value, OsError> {
        let ToolCall::StartBuild { name, goal, app, samples } = call else {
            return Err(OsError::Invalid("this call starts no build".into()));
        };
        let id = self.begin_build(name, goal, app.as_deref(), samples)?;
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
        samples: &[String],
    ) -> Result<String, OsError> {
        if !self.has_agent() {
            return Err(OsError::Invalid(
                "no agent is connected. Choose one in Settings, on the page Agent".into(),
            ));
        }
        let mut copies = Vec::new();
        for path in samples {
            copies.push((format!("{SAMPLES}{path}"), self.workspace.read(path)?));
        }
        let id = self.start_build(name, goal, app)?;
        for (path, text) in copies {
            self.write_build_file(&id, &path, &text)?;
        }
        self.ask_builder(&id, goal)?;
        Ok(id)
    }

    /// `os.change_build`: the person wants something else, or wants the agent to go on.
    pub(crate) fn change_build(&mut self, message: &Message) -> Result<(), OsError> {
        let id = crate::desktop::text(message, "build")?;
        let prompt = message.text("prompt").map(str::trim).filter(|prompt| !prompt.is_empty());
        let prompt = prompt.ok_or_else(|| OsError::Invalid("the message needs `prompt`".into()))?;
        if self.builds.get(id)?.build.state == BuildState::Working {
            return Err(OsError::Invalid("the agent still works on it. Stop it first".into()));
        }
        if !self.has_agent() {
            return Err(OsError::Invalid("no agent is connected".into()));
        }
        self.set_build_state(id, BuildState::Working)?;
        self.ask_builder(id, prompt)
    }

    fn ask_builder(&mut self, id: &str, prompt: &str) -> Result<(), OsError> {
        let run = self.ask_agent(
            AgentPrompt {
                window_id: format!("{CONVERSATION}{id}"),
                prompt: prompt.into(),
                target: None,
                background: false,
                input: None,
                scheduled: None,
                with_copied: false,
            },
            false,
        )?;
        self.set_build_run(id, Some(run))
    }
}

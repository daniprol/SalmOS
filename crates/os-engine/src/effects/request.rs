//! A command with who wants it, and what came of it.

use std::sync::Arc;

use os_core::{Actor, ChangeKind, Command, PictureForModel};
use serde_json::Value;

use crate::documents::AddedPicture;
use crate::history::Step;

/// A command together with who wants it and who gets the result.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Who caused it.
    pub actor: Actor,
    /// The window it comes from.
    pub window_id: String,
    pub command: Command,
    /// An agent wrote some of the window's code.
    pub code_was_patched: bool,
    /// What it is part of in the history. `None` when the OS started it.
    pub step: Option<Step>,
    /// Set when an agent's tool waits for the result. Then the window hears nothing.
    pub ticket: Option<u64>,
}

impl Request {
    /// The actor for everything that follows from this request. Nobody knows what code that an
    /// agent wrote does with a click, a result or a message, so it always acts for itself, as an
    /// agent with the window's name.
    pub fn acting_as(&self) -> Actor {
        if self.code_was_patched {
            Actor::Agent(self.window_id.clone())
        } else {
            self.actor.clone()
        }
    }

    /// The run of the agent that it is a part of.
    pub fn run(&self) -> Option<&str> {
        self.step.as_ref()?.run.as_deref()
    }

    /// Whether the person did it, at any of their computers, or an original app goes on with what the person did. The result of
    /// a command comes from the OS, whoever wanted it, so this looks at who began. `None` when the OS
    /// itself did, for example because a file changed.
    pub fn is_for_person(&self) -> Option<bool> {
        let began = match (&self.actor, &self.step) {
            _ if self.code_was_patched => return Some(false),
            (Actor::System, Some(step)) => &step.actor,
            (Actor::System, None) => return None,
            (actor, _) => actor,
        };
        Some(began.is_owner())
    }

    /// Whether the event with this number led to it, directly or through results.
    pub fn belongs_to(&self, seq: u64) -> bool {
        self.step.as_ref().is_some_and(|step| step.seq == seq)
    }
}

/// What a command that worked has to say.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    /// The message for the window. Empty for commands that need no answer.
    pub msg_type: &'static str,
    pub payload: Value,
    /// What undo has to take back.
    pub change: Option<ChangeKind>,
    /// The outermost folder that was made for it. Undo takes that away too.
    pub made_folder: Option<String>,
    /// The runtime puts it into its document when the work is done.
    pub picture: Option<Box<AddedPicture>>,
    /// What the agent that asked for it gets to see.
    pub pictures: Vec<Arc<PictureForModel>>,
    /// Files may be different now, so file lists should refresh.
    pub files_changed: bool,
}

/// The name of a command in Lua and JSON, such as `run_shell`.
pub(crate) fn command_name(command: &Command) -> String {
    serde_json::to_value(command)
        .ok()
        .and_then(|json| Some(json.get("cmd")?.as_str()?.to_string()))
        .unwrap_or_default()
}

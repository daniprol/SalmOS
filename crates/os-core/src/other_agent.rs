//! Agents that are programs of others, such as Claude Code and Codex. They can do a request instead of the
//! agent of SalmOS, on a copy of the person's files.
//!
//! Such a program carries out its own steps, and asking first is only its politeness. So SalmOS starts it with
//! limits that the system enforces: it can change the copy and a home that is gone with it, and nothing else. All that it
//! does to windows goes through SalmOS like the calls of any [`Brain`].

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;
use crate::ports::Brain;

/// Such an agent, as the screens show it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OtherAgent {
    /// Such as `claude`.
    pub id: String,
    /// Such as `Codex`.
    pub name: String,
    pub state: OtherState,
    /// The command that puts it on this computer.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub get: String,
    /// The command with which the person signs in. Empty when only a key works.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sign_in: String,
    /// The name of the key that it uses, one of those that SalmOS keeps.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// The company that the key is from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key_from: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OtherState {
    Ready,
    /// It is not on this computer yet.
    #[default]
    Missing,
    /// It has neither a key nor an account.
    SignedOut,
    /// This computer can't keep it in the copy.
    NotHere,
}

/// What SalmOS needs from outside to work with one of them.
#[derive(Clone)]
pub struct AgentProgram {
    /// How it is now. Looks at a few files, so it is quick.
    pub look: Arc<dyn Fn() -> OtherAgent + Send + Sync>,
    pub start: Arc<dyn Fn() -> Result<HowToStart, OsError> + Send + Sync>,
    /// Speaks with the program that was started. The engine stops it when the request is over.
    pub talk: Arc<dyn Fn(Started) -> Box<dyn Brain> + Send + Sync>,
}

/// What to start, and what it may touch besides the copy.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HowToStart {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    /// All that it gets besides the few variables that every command gets.
    pub variables: Vec<(String, String)>,
    /// Folders and files that it can read, such as its own.
    pub reads: Vec<PathBuf>,
    /// Files for its own home, by their paths there. The home is new for each request and gone after it, so that
    /// nothing that it changes there lasts.
    pub files: Vec<(String, String)>,
}

/// A program that runs, with its streams.
pub struct Started {
    /// Where it works: the copy of the files.
    pub folder: PathBuf,
    pub input: Box<dyn Write + Send>,
    pub output: Box<dyn Read + Send>,
    /// The end of what it complained about, to say why it ended.
    pub last_words: Arc<dyn Fn() -> String + Send + Sync>,
}

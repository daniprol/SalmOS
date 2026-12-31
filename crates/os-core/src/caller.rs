//! Agents that run outside of SalmOS, such as a Claude Code in a terminal, and use windows from there.
//!
//! They come through one [`Door`], which is closed until the person opens it in the settings. Each one asks before its
//! first look, and the person chooses the [`Scope`] that it gets. What it does then goes through the harness like the calls of the
//! person's own agent, and through the same gate. See `docs/inside/agents.md`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::agent::{ToolCall, ToolResult};
use crate::error::OsError;
use crate::share::Scope;

/// How agents outside of SalmOS reach it.
#[derive(Clone)]
pub struct Door {
    pub ways: Vec<WayIn>,
    pub open: OpenDoor,
}

/// Lets them in until what it returns is dropped.
pub type OpenDoor = Arc<dyn Fn(HearCaller) -> Result<Box<dyn Send>, OsError> + Send + Sync>;
/// Can be called on any thread.
pub type HearCaller = Arc<dyn Fn(CallerNews) + Send + Sync>;

/// What a person does once so that a program knows about SalmOS.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WayIn {
    /// The name of the program, such as `Claude Code`.
    pub name: String,
    pub command: String,
}

/// What comes through the door.
pub enum CallerNews {
    /// `caller` is the number of its connection, and no two have the same while the door is open. `name` is what it says
    /// about itself, so anything can stand there.
    Called { caller: u64, name: String, call: Box<ToolCall>, answer: AnswerCaller },
    /// The connection is over.
    Left { caller: u64 },
}

/// Gets the result of a call. When it is dropped, nobody carries out the call any more.
pub type AnswerCaller = Box<dyn FnOnce(ToolResult) + Send>;

/// What the settings show about it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Outside {
    pub ways: Vec<WayIn>,
    /// Why nobody can come in although the person wants it. Usually empty.
    pub problem: String,
    pub callers: Vec<Caller>,
}

/// An agent outside of SalmOS that is connected and has asked for windows.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Caller {
    pub id: String,
    pub name: String,
    /// What the person gave it. `None` before their answer, and when it is over.
    pub scope: Option<Scope>,
    /// The name of the window or the workspace.
    pub place: String,
    /// The person said no, or ended it. It has to connect again before it can ask again.
    pub is_over: bool,
}

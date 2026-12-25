//! What the OS remembers so that it can go back in time and survive a crash.

use serde::{Deserialize, Serialize};

use crate::agent::{ToolCall, ToolResult};
use crate::app::AppState;
use crate::event::Message;

/// One undoable step. It holds both sides, so it works in either direction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// The event that caused it.
    pub seq: u64,
    pub at_ms: u64,
    pub window_id: String,
    /// What a person reads in the history, such as `human: save`.
    pub label: String,
    pub kind: ChangeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChangeKind {
    /// An app's model or code changed.
    App { before: AppState, after: AppState },
    /// A text file was written. `before` is `None` when it didn't exist.
    FileWritten { path: String, before: Option<String>, after: String },
    /// A file or folder was moved to the trash.
    FileTrashed { path: String, trash_path: String },
}

/// One tool call of an agent. It is stored before it runs with no `result`, and again after.
/// A step that has no result at startup was interrupted, and must not simply run again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalStep {
    pub task_id: String,
    pub step: u32,
    pub call: ToolCall,
    pub result: Option<ToolResult>,
}

/// A message to deliver later. It keeps the actor that asked for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub id: u64,
    pub due_ms: u64,
    pub message: Message,
}

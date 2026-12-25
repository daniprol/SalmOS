//! What this computer and the agent are busy with. The activity monitor shows it.

use serde::{Deserialize, Serialize};

/// How busy the computer is at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    /// Of all processors together, from 0 to 100.
    pub processor: f32,
    /// How many there are.
    pub processors: usize,
    /// In bytes, like all others.
    pub memory_used: u64,
    pub memory_total: u64,
    /// Of the disk with the workspace. Both are 0 when nobody knows.
    pub disk_used: u64,
    pub disk_total: u64,
}

/// Asks for a new reading and returns the one before it, at once. `None` while there is none. It is
/// only called while somebody looks at the numbers.
pub type Gauge = Box<dyn FnMut() -> Option<Reading>>;

/// What runs now, and can be stopped.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Work {
    /// The clock when this was written down.
    pub now_ms: u64,
    /// Why the agent is paused, in a sentence. It then keeps its requests and starts nothing.
    pub paused: Option<String>,
    /// What the agent does first, then the commands.
    pub items: Vec<WorkItem>,
}

/// One thing that runs, or waits for its turn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkItem {
    pub kind: WorkKind,
    /// For `os.cancel` or `os.stop`.
    pub id: String,
    pub what: String,
    /// Who started it, in a word.
    pub by: String,
    /// `None` while it waits.
    pub since_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    /// A request to the agent.
    Request,
    /// A request to the agent that nobody typed just now.
    Scheduled,
    /// A shell command.
    Command,
}

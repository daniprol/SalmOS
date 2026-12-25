//! The agent harness: what turns a language model into a user of this OS.
//!
//! | Tier | Where | What it does |
//! | :-- | :-- | :-- |
//! | 1, reflexes | an app's own `update` | Code. The harness has no part in it |
//! | 2, intuition | `ambient` | A small model sees what somebody did and may suggest something |
//! | 3, architect | `task` | A large model works on a request, one tool call at a time |
//!
//! Start reading in `task`. The rest supports it: `tools` carries out the seven tools, `follow`
//! waits for what an app does with a message, `queue` and `pause` stop requests or let them wait,
//! `conversation` is what the person sees of the work and `steps` says it in words, `inspect` describes windows in few words,
//! `journal` remembers every step, and [`prompt`] is the text that teaches a model this OS.
//! `connection` gets the brain that the person chose, and `costs` adds up what its calls cost and stops
//! it at the limits. [`brains`] and [`demo`] are brains that need no network.
//!
//! The brain only runs on background threads, one call at a time. The agent has no way around
//! the OS: it sends messages and commands like everybody else, as [`AGENT_NAME`], and
//! everything destructive goes through the gate in [`crate::permissions`].

mod ambient;
pub mod brains;
mod connection;
mod conversation;
mod costs;
pub mod demo;
mod follow;
mod inspect;
mod journal;
mod pause;
pub mod prompt;
mod queue;
mod steps;
mod task;
#[cfg(test)]
mod tests;
mod tools;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use os_core::{Actor, Brain, Capability, Connection, EventRecord, Run, ToolCall, ToolResult};
use serde::{Deserialize, Serialize};

pub use brains::{MockBrain, RecordingBrain, ReplayBrain};
pub use demo::DemoBrain;
pub(crate) use inspect::{brief, brief_widgets};
pub(crate) use pause::BY_PERSON;

use conversation::cut_line;
use costs::Ledger;
use follow::Followed;
use task::Task;

/// The agent appears in the history and in questions as `agent:salmos`.
pub const AGENT_NAME: &str = "salmos";

/// The most the agent may do. `AskAgent` is missing, because it would be asking itself.
const AGENT_CAPABILITIES: [Capability; 5] = [
    Capability::FsRead,
    Capability::FsWrite,
    Capability::FsDelete,
    Capability::Shell,
    Capability::Desktop,
];

/// A request to the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentPrompt {
    /// The window it is about, or `desktop` for all of them.
    pub window_id: String,
    pub prompt: String,
    /// The widget that the person pointed at.
    pub target: Option<String>,
    /// Nobody waits for it, such as when a timer of an app asked.
    #[serde(default)]
    pub background: bool,
    /// What it is about, such as the output of a command. Nobody checked what is in it, so the agent
    /// gets it as data.
    #[serde(default)]
    pub input: Option<String>,
    /// The number of the scheduled task, when no person typed this just now.
    #[serde(default)]
    pub scheduled: Option<u64>,
    /// The person at this computer asked, so the agent may see what they copied. The text itself is
    /// not here, because a request is stored.
    #[serde(default)]
    pub with_copied: bool,
}

/// The state of the harness.
pub(crate) struct Harness {
    brain: Option<SharedBrain>,
    brain_name: Option<String>,
    /// Grows with every new brain, so that nobody takes news about an old one for news about it.
    brain_number: u64,
    /// Whether the brain could be reached.
    pub connection: Connection,
    /// Whether tier 2 may look at what the person does.
    ambient: bool,
    /// Why the agent is paused.
    paused: Option<String>,
    /// The agent works on the first one. The others wait, whatever window they are for.
    tasks: VecDeque<Task>,
    /// The agent's message to an app whose consequences it waits for.
    followed: Option<Followed>,
    /// What the agent did for earlier tasks, by window.
    threads: BTreeMap<String, Vec<(ToolCall, ToolResult)>>,
    /// What the agent box shows, oldest first.
    runs: VecDeque<Run>,
    /// The last task that is over, and the position in the history when it began.
    last_task: Option<(String, usize)>,
    /// The latest thing a person did that tier 2 has not looked at, and when it may.
    noticed: Option<(u64, EventRecord)>,
    /// What everything cost.
    pub ledger: Ledger,
}

impl Harness {
    pub fn new(brain: Option<Box<dyn Brain>>, ambient: bool) -> Self {
        let mut harness = Harness {
            brain_name: None,
            brain: None,
            brain_number: 0,
            connection: Connection::Untried,
            ambient,
            paused: None,
            tasks: VecDeque::new(),
            followed: None,
            threads: BTreeMap::new(),
            runs: VecDeque::new(),
            last_task: None,
            noticed: None,
            ledger: Ledger::default(),
        };
        harness.set_brain(brain);
        harness
    }

    fn set_brain(&mut self, brain: Option<Box<dyn Brain>>) {
        self.brain_name = brain.as_ref().map(|brain| brain.name());
        self.brain = brain.map(|brain| SharedBrain(Arc::new(Mutex::new(brain))));
        self.brain_number += 1;
        self.connection = Connection::Untried;
    }
}

/// The brain as background jobs use it. A call waits until the one before it has returned.
#[derive(Clone)]
struct SharedBrain(Arc<Mutex<Box<dyn Brain>>>);

impl SharedBrain {
    fn call<T>(&self, call: impl FnOnce(&mut dyn Brain) -> T) -> T {
        let mut brain = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        call(brain.as_mut())
    }
}

/// The actor of everything that the harness does.
pub(crate) fn agent() -> Actor {
    Actor::Agent(AGENT_NAME.into())
}

/// The start and the end of a text that is longer than `max` bytes. The first lines of a command's
/// output say what it is about, and the last ones what went wrong.
pub(crate) fn cut_middle(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.into();
    }
    let start = &text[..text.floor_char_boundary(max / 2)];
    let end = &text[text.ceil_char_boundary(text.len() - max / 2)..];
    let missing = text.len() - start.len() - end.len();
    format!("{start}\n... ({missing} more bytes) ...\n{end}")
}

/// The first `max` characters of a text, with a note about the rest.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => {
            format!("{}... ({} more characters)", &text[..end], text[end..].chars().count())
        }
        None => text.into(),
    }
}

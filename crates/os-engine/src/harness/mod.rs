//! The agent harness: what turns a language model into a user of this OS.
//!
//! | Tier | Where | What it does |
//! | :-- | :-- | :-- |
//! | 1, reflexes | an app's own `update` | Code. The harness has no part in it |
//! | 2, quick questions | `ideas` | A model answers one question without tools, such as what the person could do next, or how a job goes on that they began by hand |
//! | 3, architect | `task` | A large model works on a request, one tool call at a time |
//!
//! Start reading in `task`, which leads every request from its first question to its end. `think`
//! asks the model, `calls` carries out what it answers with the `tools`, and `follow` waits for what
//! an app does with a message, and `helpers` for the agents that an agent starts. `queue` decides whose turn it is and stops requests, and `pause` lets
//! them wait. `just_did` knows what the person did by hand, and `going_on` does the rest of it. `entries` finds in a file what belongs into a window. `seen` keeps two of them from overwriting each other's work.
//!
//! What people see of it is a [`Run`] for each request: `conversation` keeps them, `progress` shows their
//! steps while they happen and `steps` says them in words, `memory` stores them and tells the model about the earlier ones, and `undo`
//! takes one back. `visiting` has the tasks of agents outside of SalmOS. `modes` knows how much each of them may do. `inspect` describes windows in few words, `code` what they are made
//! from, and `around` what else is there. `trying` tries a change of an app before the person sees it, and
//! [`prompt`] is the text that teaches a model this OS. `connection` gets the brain that the person
//! chose, and `costs` adds up what its calls cost and stops it at the limits. [`brains`] and [`demo`]
//! are brains that need no network.
//!
//! Brains only run on background threads. The agent has no way around the OS: it sends messages and
//! commands like everybody else, as [`AGENT_NAME`], and everything destructive goes through the gate
//! in [`crate::permissions`].

mod around;
pub mod brains;
mod calls;
mod code;
mod connection;
mod conversation;
mod costs;
pub mod demo;
mod edits;
mod entries;
mod follow;
mod foreseen;
mod found;
mod going_on;
mod handed_names;
mod handed_rows;
mod handing;
mod helpers;
mod ideas;
mod inspect;
mod just_did;
mod line_changes;
mod memory;
mod modes;
pub(crate) mod pages;
mod pause;
mod progress;
pub mod prompt;
mod queue;
mod rounds;
mod schemas;
mod seen;
mod seen_rows;
mod steps;
mod task;
#[cfg(test)]
mod tests;
mod think;
mod tools;
mod trying;
mod undo;
mod visiting;

use std::collections::VecDeque;

use os_core::{Actor, Attempt, Brain, Capability, Connection, Conversation, Run, Source};

pub use brains::{MockBrain, RecordingBrain, ReplayBrain};
pub use demo::DemoBrain;
pub use entries::Wanted;
pub(crate) use found::Found;
pub use going_on::GoOn;
pub(crate) use inspect::{brief, brief_widgets, is_cut, shorten_texts};
pub(crate) use pause::BY_PERSON;
pub use think::News;
pub(crate) use trying::AppChange;

use connection::SharedBrain;
pub(crate) use conversation::cut_line;
use costs::Ledger;
use ideas::Asked;
use task::{Task, Wait};
pub(crate) use tools::{Ran, ToolAnswer, name_of};

/// The agent appears in the history and in questions as `agent:salmos`.
pub const AGENT_NAME: &str = "salmos";

/// The most the agent may do. `AskAgent` is missing, because it would be asking itself.
const AGENT_CAPABILITIES: [Capability; 6] = [
    Capability::FsRead,
    Capability::FsWrite,
    Capability::FsDelete,
    Capability::Shell,
    Capability::Desktop,
    Capability::Web,
];

/// A request to the agent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AgentPrompt {
    /// The window it is about, or `desktop` for all of them.
    pub window_id: String,
    /// The conversation that it continues, when that is not the one of the window.
    pub conversation: Option<String>,
    pub prompt: String,
    /// The widget that the person pointed at.
    pub target: Option<String>,
    /// The files that they gave along with it.
    pub given: Vec<String>,
    /// Nobody waits for it, such as when a timer of an app asked.
    pub background: bool,
    /// What it is about, such as the output of a command. Nobody checked what is in it, so the agent
    /// gets it as data.
    pub input: Option<String>,
    /// The number of the scheduled task, when no person typed this just now.
    pub scheduled: Option<u64>,
    /// The person at this computer asked, so the agent may see what they copied.
    pub with_copied: bool,
    /// They asked, also through an app. Everybody else gets the mode Ask.
    pub by_person: bool,
    /// A guest asked and reads the answer, so the agent doesn't get what the person wrote about themselves.
    pub for_guest: bool,
    /// Whose words are in it, other than the person's.
    pub foreign: Vec<Source>,
    /// How often the brain may be asked for it, when that is not the usual number.
    pub max_turns: Option<usize>,
    /// How many copies of the files the person wants the work on: none, one, or one for each of several
    /// attempts. Without a choice it goes on with the copy that waits in the conversation.
    pub copies: Option<usize>,
    /// The id of the program of others that does it, see [`os_core::OtherAgent`]. The person chose it.
    pub with: Option<String>,
    /// It is one of several attempts.
    pub attempt: Option<Attempt>,
    /// The person did the first part by hand, and this goes on with it, see `going_on`.
    pub goes_on: Option<GoOn>,
    /// The entries that it should find, with [`GoOn::Entries`].
    pub wanted: Option<Wanted>,
}

/// The state of the harness.
pub(crate) struct Harness {
    /// For everything when the brain can't be there more than once.
    brain: Option<SharedBrain>,
    /// Never asked anything. It only makes a brain for each run and for ideas, so that they need not wait
    /// for each other.
    spare: Option<Box<dyn Brain>>,
    brain_name: Option<String>,
    /// Grows with every new brain, so that nobody takes news about an old one for news about it.
    brain_number: u64,
    /// Whether the brain could be reached.
    pub connection: Connection,
    /// Why the small model said nothing about a letter the last time.
    pub suggestion_problem: Option<String>,
    /// Whether the person got a note about that already.
    told_problem: bool,
    /// Why all agents are paused.
    paused: Option<String>,
    /// What the agents have not finished, oldest first.
    tasks: Vec<Task>,
    /// What people see of the tasks, also of those that are over. Oldest first.
    runs: VecDeque<Run>,
    /// What people chose for a conversation. Most have nothing to remember and are not here.
    conversations: Vec<Conversation>,
    /// What the person wanted ideas for last.
    ideas: Option<Asked>,
    /// How often they wanted some.
    asked: u64,
    /// What everything cost.
    pub ledger: Ledger,
}

impl Harness {
    /// How many agents wait for an answer of their model.
    pub fn thinking(&self) -> usize {
        self.tasks.iter().filter(|task| matches!(task.waiting_for, Wait::Brain)).count()
    }

    pub fn new(brain: Option<Box<dyn Brain>>) -> Self {
        let mut harness = Harness {
            brain: None,
            spare: None,
            brain_name: None,
            brain_number: 0,
            connection: Connection::Untried,
            suggestion_problem: None,
            told_problem: false,
            paused: None,
            tasks: Vec::new(),
            runs: VecDeque::new(),
            conversations: Vec::new(),
            ideas: None,
            asked: 0,
            ledger: Ledger::default(),
        };
        harness.set_brain(brain);
        harness
    }

    pub(crate) fn task(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }

    pub(crate) fn run(&self, id: &str) -> Option<&Run> {
        self.runs.iter().find(|run| run.id == id)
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

/// How a text ends that [`cut`] made shorter.
pub(crate) const CUT_END: &str = " more characters)";

/// The first `max` characters of a text, with a note about the rest.
pub(crate) fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => {
            format!("{}... ({}{CUT_END}", &text[..end], text[end..].chars().count())
        }
        None => text.into(),
    }
}

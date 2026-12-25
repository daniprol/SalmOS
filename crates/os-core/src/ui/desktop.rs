//! The whole screen as data, with the conversation in the agent box.

use serde::{Deserialize, Serialize};

use super::UiNode;

/// Everything on the screen, back to front. This is what a renderer draws, what a remote
/// viewer receives and what an agent inspects.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Desktop {
    pub theme: String,
    /// The taskbar: a `Row`. The renderer adds the Ask button and the clock.
    pub bar: Option<UiNode>,
    /// Desktop icons, one per app.
    pub icons: Vec<UiNode>,
    /// The visible windows. The last one is in front.
    pub windows: Vec<UiNode>,
    /// The ids of the windows in which the person tries an app before it is installed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trials: Vec<String>,
    /// The id of the window that gets the keyboard.
    pub focused: Option<String>,
    /// The permission question being asked, if any.
    pub permission: Option<UiNode>,
    /// What the agent box shows.
    #[serde(default)]
    pub agent: AgentStatus,
}

/// The conversation with the agent, and whether there is an agent at all.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentStatus {
    pub connected: bool,
    /// Why it is paused, in a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<String>,
    /// Oldest first.
    pub exchanges: Vec<Exchange>,
}

/// One request to the agent and what became of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    /// Stays the same while the rest changes.
    pub id: String,
    /// The window that the request is about, or `desktop`.
    pub window_id: String,
    /// The title that the window had then. Empty for `desktop`.
    pub window_title: String,
    pub request: String,
    /// What the agent did for it, in a few words each.
    pub steps: Vec<String>,
    /// What the agent said.
    pub reply: String,
    pub outcome: Outcome,
    /// The window that asked shows the answer itself, so the agent box need not open for it.
    #[serde(default)]
    pub shown_in_window: bool,
    /// `os.travel` to here takes back everything that the task changed. Only as long as nothing
    /// else has changed since.
    #[serde(default)]
    pub undo_to: Option<usize>,
    /// Set together with `undo_to` when the work changed texts, code or data. Then `ReadChanges`
    /// from there to this position shows what is different.
    #[serde(default)]
    pub compare_to: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Another request comes first.
    Waiting,
    Working,
    Done,
    /// The person stopped it, or closed the window.
    Stopped,
    Failed(String),
}

impl Outcome {
    /// Whether there is more to come.
    pub fn is_open(&self) -> bool {
        matches!(self, Outcome::Waiting | Outcome::Working)
    }
}

impl Exchange {
    /// The agent's words, or else what it did: `Done. Changed Notes, wrote a.txt.`
    pub fn said(&self) -> String {
        /// A longer list says how much is missing.
        const MAX_STEPS: usize = 4;
        if !self.reply.is_empty() || self.steps.is_empty() {
            return if self.reply.is_empty() { "Done.".into() } else { self.reply.clone() };
        }
        let mut said = String::from("Done. ") + &self.steps[0];
        for step in &self.steps[1..self.steps.len().min(MAX_STEPS)] {
            let mut letters = step.chars();
            let first = letters.next().map(|first| first.to_lowercase().to_string());
            said += &format!(", {}{}", first.unwrap_or_default(), letters.as_str());
        }
        match self.steps.len().saturating_sub(MAX_STEPS) {
            0 => said + ".",
            more => format!("{said}, and {more} more."),
        }
    }
}

impl AgentStatus {
    /// The request that the agent works on now. A paused agent works on nothing.
    pub fn working(&self) -> Option<&Exchange> {
        if self.paused.is_some() {
            return None;
        }
        self.exchanges.iter().find(|exchange| exchange.outcome == Outcome::Working)
    }
}

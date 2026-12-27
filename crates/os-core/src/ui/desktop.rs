//! The whole screen as data, with the conversations in the agent box.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{UiNode, WidgetMenu};
use crate::branch::Branch;
use crate::display::Sizes;
use crate::run::{Conversation, Outcome, Run};
use crate::shortcut::Shortcuts;

/// Everything on the screen, back to front. This is what a renderer draws, what a remote
/// viewer receives and what an agent inspects.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Desktop {
    pub theme: String,
    /// How large the parts of the theme are.
    #[serde(default, skip_serializing_if = "Sizes::is_usual")]
    pub sizes: Sizes,
    /// The taskbar: a `Row`. The renderer adds the Ask button and the clock.
    pub bar: Option<UiNode>,
    /// The icons on the desktop, for apps and files, in the order that the person chose.
    pub icons: Vec<UiNode>,
    /// What a right click on an icon offers, and on the desktop itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menus: Vec<WidgetMenu>,
    /// The visible windows. The last one is in front.
    pub windows: Vec<UiNode>,
    /// The ids of the windows in which the person tries an app before it is installed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trials: Vec<String>,
    /// How many new things wait in a window, by its id. Only the windows where something does.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub news: BTreeMap<String, usize>,
    /// The id of the window that gets the keyboard.
    pub focused: Option<String>,
    /// What the person has to allow or refuse, oldest first. Each can be answered on its own.
    #[serde(default)]
    pub questions: Vec<UiNode>,
    /// What the agent box shows.
    #[serde(default)]
    pub agent: AgentStatus,
    /// The keyboard shortcuts.
    #[serde(default)]
    pub shortcuts: Shortcuts,
}

/// The conversations with the agent, and whether there is an agent at all.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentStatus {
    pub connected: bool,
    /// Whether this computer keeps the commands of agents in the workspace.
    #[serde(default)]
    pub confined: bool,
    /// Why all agents are paused, in a sentence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused: Option<String>,
    /// `desktop` and those of the open windows that have one.
    #[serde(default)]
    pub conversations: Vec<Conversation>,
    /// The latest of each conversation, oldest first.
    pub runs: Vec<Run>,
    /// The copies that these runs work on or that wait for the person.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<Branch>,
}

impl AgentStatus {
    pub fn run(&self, id: &str) -> Option<&Run> {
        self.runs.iter().find(|run| run.id == id)
    }

    /// The first request that an agent works on now. A paused agent works on nothing.
    pub fn working(&self) -> Option<&Run> {
        if self.paused.is_some() {
            return None;
        }
        self.runs.iter().find(|run| run.outcome == Outcome::Working && !run.paused)
    }
}

//! The whole screen as data, with the conversations in the agent box.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{IconName, Notice, UiNode, WidgetMenu};
use crate::branch::Branch;
use crate::display::Sizes;
use crate::idea::Ideas;
use crate::marks::WindowMarks;
use crate::other_agent::OtherAgent;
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
    /// What the person must know about a window, by its id, such as who else uses it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub signs: BTreeMap<String, WindowSign>,
    /// The windows whose app an agent changed, by their id. They have a mark in the title, and this is what it
    /// says while the mouse is on it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub changed: BTreeMap<String, String>,
    /// The parts of a window that an agent changed last, by its id. A screen outlines them for a moment.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outlined: BTreeMap<String, Outlined>,
    /// What agents did in the windows, by their id. See [`crate::marks`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub marks: BTreeMap<String, WindowMarks>,
    /// How many new things wait in a window, by its id. Only the windows where something does.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub news: BTreeMap<String, usize>,
    /// What apps tell the person, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<Notice>,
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
    /// This is not the whole desktop, but what the person moved to another computer of theirs. That one shows
    /// it as long as it gets it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub second_screen: bool,
    /// The id of the device that it is from, while the person looks at it on another one. Whoever shows it sets
    /// this, so it is empty everywhere else.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub device: String,
}

/// A strip below the title of a window. The OS draws it and not the app, so that no app can leave it
/// out or make it say something else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowSign {
    pub icon: IconName,
    /// One short sentence, such as `Marta can use this window`.
    pub text: String,
    /// `Link`s at its right end, such as Stop. Their messages go to the window.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<UiNode>,
}

/// What a change of an agent did to a window that everybody sees.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Outlined {
    /// It goes up each time that a screen has to show something, so that it does it only once.
    pub turn: u64,
    /// What the title says meanwhile, such as `2 new` and `1 removed`. Without enough room it leaves out the first
    /// ones, because the outlines show those best.
    pub words: Vec<String>,
    pub parts: Vec<OutlinedPart>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OutlinedPart {
    /// The way to the widget, as positions in [`UiNode::children`]. Empty for all that is in the window.
    pub path: Vec<usize>,
    /// Only this column of a table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<usize>,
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
    /// The agents of others that can do a request instead, see [`OtherAgent`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<OtherAgent>,
    /// What to do next, after the person asked for ideas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ideas: Option<Ideas>,
    /// The window in front, when the person just changed something there by hand that `os.ask` with `go_on` could
    /// go on with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub can_go_on: Option<String>,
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

/// The start of the id of a window's button in the taskbar, such as `window:notes-1`.
pub const WINDOW_BUTTON: &str = "window:";

/// The id of the button in the taskbar for the window with this id.
pub fn window_button_id(window: &str) -> String {
    format!("{WINDOW_BUTTON}{window}")
}

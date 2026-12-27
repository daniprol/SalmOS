//! What an app is. Built-in Rust apps and Lua apps implement the same trait.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::activity::{Reading, Work};
use crate::branch::Branch;
use crate::build::Build;
use crate::circle::Circle;
use crate::display::Display;
use crate::error::OsError;
use crate::event::{Actor, Command, EventRecord, Message};
use crate::language::Language;
use crate::mode::Source;
use crate::package::{Installed, May};
use crate::program::Computer;
use crate::run::Run;
use crate::schedule::ScheduledTask;
use crate::service::ServiceInfo;
use crate::settings::{AgentSetup, Settings};
use crate::share::{DeviceInfo, Invite, Space};
use crate::shortcut::Shortcuts;
use crate::ui::{IconName, UiNode};
use crate::usage::UsageReport;

/// An app follows the Elm architecture: a model, an `update` that changes it, and a `view`
/// that describes it. Both must be fast and must not touch the outside world; anything slow
/// or dangerous is a returned [`Command`].
pub trait App {
    /// The app's name in the registry, such as `notes`.
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    /// For an app that is not in the registry, because an agent wrote it.
    fn icon(&self) -> IconName {
        IconName::File
    }

    /// The model, as an agent sees it.
    fn state_json(&self) -> Value;
    /// The message types that `update` understands, so an agent knows what it can send.
    fn available_messages(&self) -> Vec<String>;
    /// What belongs into those messages that no widget sends. The others have the fields of their widget.
    fn message_fields(&self) -> MessageFields {
        MessageFields::new()
    }

    fn update(&mut self, msg: Message) -> Vec<Command>;
    /// The window's content. The root must be a [`UiNode::Window`].
    fn view(&self) -> UiNode;

    /// Changes the running app with Lua code. When it fails, the app must stay as it was.
    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError>;

    /// Everything needed to bring the app back to this moment.
    fn snapshot(&self) -> AppState;
    fn restore(&mut self, state: &AppState) -> Result<(), OsError>;

    /// The most this app may do. Lua patches can't add to it.
    fn capabilities(&self) -> Vec<Capability> {
        Vec::new()
    }

    /// The tools of outside services that it may use, such as `github.list_issues`, one by one. Lua
    /// patches can't add to them.
    fn services(&self) -> Vec<String> {
        Vec::new()
    }

    /// The only folders of the workspace that it can use, such as `trips`. Without any, it is the whole
    /// workspace. Lua patches can't change them.
    fn folders(&self) -> Vec<String> {
        Vec::new()
    }

    /// The websites that it can get data from, such as `api.weather.example`. Lua patches can't add to them. With
    /// a `*`, the person can.
    fn sites(&self) -> Vec<String> {
        Vec::new()
    }

    /// The top-level fields of the model that the OS keeps for the next window of the app.
    fn remembers(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether undo is about its model too. Not in an app like an editor, whose model only says which file
    /// shows: undo is about what is in the files then, and never closes one.
    fn undoes_model(&self) -> bool {
        true
    }

    /// The names of its views, such as `Board`, for a second window on the same data. `None` when there can't
    /// be a second one, because not everything that the app shows is in its model.
    fn views(&self) -> Option<Vec<String>> {
        None
    }

    /// A window whose widgets fit between the messages of a talk, see [`CARD`].
    fn card(&self) -> Option<UiNode> {
        None
    }

    /// Shows one of its views from now on.
    fn view_as(&mut self, name: &str) -> Result<(), OsError> {
        Err(OsError::Invalid(format!("the app has no view `{name}`")))
    }

    /// Whether the app is about the person's private words, such as their mail. Then what they type
    /// and click there is not stored, and no model suggests anything about it. What [`App::snapshot`]
    /// has is stored in the history, so those words can't be in it.
    fn is_private(&self) -> bool {
        false
    }

    /// The model as the OS keeps it for the next start and for [`App::remembers`]. Without what the app
    /// can get again, and without anything that must not be stored.
    fn keeps(&self) -> Value {
        // System apps leave their model out of the history, but the next start needs it.
        let model = self.snapshot().model;
        if model.as_object().is_some_and(|fields| fields.is_empty()) {
            return self.state_json();
        }
        model
    }

    /// Whether something that the person wrote is still on its way to the disk. A window that closes
    /// waits for it, unless the person closes it a second time.
    fn is_saving(&self) -> bool {
        false
    }

    /// The window as an agent sees it: without what is only for the person.
    fn view_for_agent(&self) -> UiNode {
        self.view()
    }

    /// How many new things wait in the app, such as messages. The taskbar shows the number.
    fn news(&self) -> usize {
        0
    }

    /// What carries out a [`Command::Compute`] of this app. Only an app in WebAssembly has it.
    fn computer(&self) -> Option<Computer> {
        None
    }

    /// Why the code of the app crashed, until it gets a new state. Only the wall that the OS puts around
    /// every app answers this.
    fn crash(&self) -> Option<String> {
        None
    }

    /// Called before `view` when the desktop changed. Only system apps need it.
    fn observe(&mut self, _system: &SystemInfo) {}
}

/// For a message the names of its fields, each with a few words about what goes there:
/// `{ "add": { "value": "the text of the task" } }`.
pub type MessageFields = BTreeMap<String, BTreeMap<String, String>>;

/// The same from a table in code.
pub fn message_fields(messages: &[(&str, &[(&str, &str)])]) -> MessageFields {
    let of_one = |fields: &[(&str, &str)]| {
        fields.iter().map(|(name, about)| (name.to_string(), about.to_string())).collect()
    };
    messages.iter().map(|(message, fields)| (message.to_string(), of_one(fields))).collect()
}

/// A saved app: its model plus the Lua patches applied so far, in order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AppState {
    pub model: Value,
    #[serde(default)]
    pub patches: Vec<String>,
}

/// Something an app can be allowed to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    FsRead,
    FsWrite,
    FsDelete,
    Shell,
    AskAgent,
    /// Use the web. Only the Browser and the app drawer have it.
    Web,
    /// Read and change the person's mail. Only the Mail app has it.
    Mail,
    /// Talk with other people in chat networks. Only SalmIRC has it.
    Chat,
    /// Control the desktop with `os.` messages, such as opening apps or changing the theme.
    Desktop,
}

impl Capability {
    /// The name used in Lua and JSON, such as `fs_read`.
    pub fn name(self) -> String {
        match serde_json::to_value(self) {
            Ok(Value::String(name)) => name,
            _ => format!("{self:?}"),
        }
    }
}

/// What system apps (taskbar, history, settings) can see of the OS.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SystemInfo {
    /// The id of the current theme.
    pub theme: String,
    /// The name of the brain. `None` when no agent is connected.
    pub agent: Option<String>,
    /// `(id, name)` of every theme that can be chosen.
    pub themes: Vec<(String, String)>,
    /// The ids of those that the person added, and can remove.
    #[serde(default)]
    pub added_themes: Vec<String>,
    pub apps: Vec<AppInfo>,
    /// The apps in the drawer.
    pub saved_apps: Vec<SavedApp>,
    /// The apps that agents make or made, the latest first.
    #[serde(default)]
    pub builds: Vec<Build>,
    /// The copies of the files that agents work or worked on, oldest first.
    #[serde(default)]
    pub branches: Vec<Branch>,
    pub windows: Vec<WindowInfo>,
    /// The open invitations to this desktop, with their secret links.
    #[serde(default)]
    pub invites: Vec<Invite>,
    /// The other computers of the person.
    #[serde(default)]
    pub devices: DeviceInfo,
    /// The workspaces. A window can be in one of them.
    #[serde(default)]
    pub spaces: Vec<Space>,
    /// The cards of the windows in the workspaces of this computer, by window.
    #[serde(default)]
    pub cards: BTreeMap<String, UiNode>,
    /// The id of the one on the screen. `None` for the person's own desktop.
    #[serde(default)]
    pub space: Option<String>,
    /// How others see the person, such as `Dani`.
    #[serde(default)]
    pub person: String,
    /// The people that the person knows. Their agents can ask each other.
    #[serde(default)]
    pub circle: Circle,
    /// The latest events, oldest first.
    pub events: Vec<EventRecord>,
    /// Every change that can be undone or redone, oldest first.
    pub changes: Vec<ChangeInfo>,
    /// How many of `changes` are in effect now. The rest were undone.
    pub position: usize,
    pub settings: Settings,
    /// The screen that the desktop is on.
    #[serde(default)]
    pub display: Display,
    /// The files that the person copied or cut, until they paste them.
    #[serde(default)]
    pub copied_files: CopiedFiles,
    /// The language of SalmOS when the settings don't name one.
    #[serde(default)]
    pub computer_language: Language,
    /// The keyboard shortcuts that are in use.
    #[serde(default)]
    pub shortcuts: Shortcuts,
    /// What the agent used and probably cost.
    #[serde(default)]
    pub usage: UsageReport,
    /// How to choose the agent. `None` when it was chosen for this start already.
    #[serde(default)]
    pub agent_setup: Option<AgentSetup>,
    /// The names of the keys that are kept for the gateway. Nobody can read the keys themselves.
    pub secrets: Vec<String>,
    /// The outside services that the person can connect.
    #[serde(default)]
    pub services: Vec<ServiceInfo>,
    /// What the agent does at a certain time, in the order in which it was made.
    pub schedule: Vec<ScheduledTask>,
    /// What runs now.
    pub work: Work,
    /// What the agents did, with all details, oldest first. Only while the app `agents` is on the
    /// screen.
    #[serde(default)]
    pub runs: Vec<Run>,
    /// How busy the computer was, oldest first. Only while an activity monitor is on the screen.
    pub readings: Vec<Reading>,
}

/// Files that wait to be pasted, by their paths. All windows share them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CopiedFiles {
    pub paths: Vec<String>,
    /// Whether they go away from where they are.
    pub cut: bool,
}

/// A [`crate::Change`] without what changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangeInfo {
    /// Changes with the same number are one step.
    pub seq: u64,
    pub at_ms: u64,
    pub actor: Actor,
    pub label: String,
    /// What the agent did it for, such as `because of the request “Sort my notes”`.
    #[serde(default)]
    pub why: Option<String>,
}

/// The name of the view that an app has for the talk of a workspace.
pub const CARD: &str = "Card";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub title: String,
    pub icon: IconName,
    /// See [`App::card`].
    #[serde(default)]
    pub has_card: bool,
}

/// An app in the drawer: an agent made it and the person kept it, or it is from somebody else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedApp {
    pub info: AppInfo,
    pub tags: Vec<String>,
    pub may: May,
    /// What it would like to do. The person can have allowed less.
    #[serde(default)]
    pub asks: May,
    /// The tools of services that it reads with and never asks about, because the person said yes to them.
    #[serde(default)]
    pub agreed: Vec<String>,
    /// Set when it came as a package.
    #[serde(default)]
    pub installed: Option<Installed>,
    /// The version that it could be updated to. Empty when there is none, or the person skipped it.
    #[serde(default)]
    pub update: String,
    /// How much it remembers, such as `trips: 3, 12 KB`. Empty when that is nothing.
    #[serde(default)]
    pub holds: String,
    /// Where it has something from that is not from the person or their agent, such as the website
    /// that it was imported from.
    #[serde(default)]
    pub foreign: Vec<Source>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
    pub icon: IconName,
    pub focused: bool,
    pub minimized: bool,
    /// It is in a workspace that is not on the screen, or the other way round.
    #[serde(default)]
    pub away: bool,
    /// An agent made the app, and the drawer doesn't have it like this.
    pub unsaved: bool,
    /// See [`App::news`].
    #[serde(default)]
    pub news: usize,
}

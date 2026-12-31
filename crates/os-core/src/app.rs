//! What an app is. Built-in Rust apps and Lua apps implement the same trait.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OsError;
use crate::event::{Command, Message};
use crate::program::Computer;
use crate::system::SystemInfo;
use crate::ui::{IconName, UiNode};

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

    /// What it offers to the windows of other apps: the name of each part, with a few words about what `show`
    /// means there, such as `letters: a search`. See [`UiNode::Part`].
    fn parts(&self) -> PartNames {
        PartNames::new()
    }

    /// What it tells others when it happens, see [`Command::Tell`]: the name of each event with its fields, such as
    /// `{ "letter": { "from": "the address of the sender" } }`. The agent can wait for it, see [`crate::Wait::Told`].
    fn tells(&self) -> MessageFields {
        MessageFields::new()
    }

    /// Shows one of its views or parts from now on.
    fn view_as(&mut self, name: &str) -> Result<(), OsError> {
        Err(OsError::Invalid(format!("the app has no view `{name}`")))
    }

    /// Whether the app is about the person's private words, such as their mail. Then what they type
    /// and click there is not stored. What [`App::snapshot`]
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

    /// The Lua code that the app is made from, without its patches. An agent has to read it before it changes
    /// what the app does. `None` for an app that is written in something else.
    fn code(&self) -> Option<&str> {
        None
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

/// The parts of an app, see [`App::parts`].
pub type PartNames = BTreeMap<String, String>;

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
    /// Have a part of Mail in its window, see [`UiNode::Part`]. The app itself gets nothing of it.
    ShowMail,
    /// Have parts of other apps in its window, and say what they show. It gets nothing of them either.
    ShowApps,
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

/// The name of the view that an app has for the talk of a workspace.
pub const CARD: &str = "Card";

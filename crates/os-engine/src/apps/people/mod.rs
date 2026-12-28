//! People: the person's other computers, whom they know, and what they share. A list of pages, and the open
//! one.
//!
//! Each kind of page is a file with a `Model`, which has `update` and `view`. Its messages begin with its
//! name, and [`People::update`] only passes them on.
//!
//! - `me`: the person's own card, on the page `You`. Messages: `me_`
//! - `devices`: the other computers, on the same page. Messages: `device_`
//! - `github`: their account on GitHub, on the same page.
//! - `person`: somebody whom the person knows, or who wants that. Messages: `person_`
//! - `group`: several of them. Messages: `group_`
//! - `spaces`: what is shared now, and a page for each workspace. Messages: `space_`
//!
//! `talks` shows what went between people, and `folders` is where the person chooses what their agent may read
//! for others. What people say to each other is private, so agents see only who is there. `view` puts the list of
//! pages and the open one together.

mod adding;
mod devices;
mod folders;
pub mod github;
mod group;
mod me;
mod person;
mod spaces;
mod talks;
mod view;

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, UiNode, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::send;
use super::{PEOPLE_ID, patches_only};
use crate::lua::LuaHooks;

#[derive(Default)]
pub struct People {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    at: Place,
    /// The words in the field above the list.
    find: String,
    me: me::Model,
    devices: devices::Model,
    person: person::Model,
    group: group::Model,
    spaces: spaces::Model,
    folders: folders::Model,
    #[serde(skip)]
    times: talks::Times,
}

/// The open page.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    #[default]
    You,
    /// People on the server, see `Circle::lookup`.
    Found,
    /// By the key of the card. This one wants to be a contact.
    Waiting(String),
    Person(String),
    NewGroup,
    /// By its handle.
    Group(String),
    /// A row of `spaces`.
    Space(usize),
}

/// A row in the list of pages.
pub struct Row {
    icon: IconName,
    name: String,
    /// Such as how many new things there are.
    note: String,
}

impl Row {
    pub fn new(icon: IconName, name: impl Into<String>) -> Row {
        Row { icon, name: name.into(), note: String::new() }
    }

    fn noted(self, note: impl Into<String>) -> Row {
        Row { note: note.into(), ..self }
    }
}

impl App for People {
    fn id(&self) -> &str {
        PEOPLE_ID
    }

    fn title(&self) -> &str {
        tr("People")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let known = ["who", "find", "person_show", "files_changed", "dir_listed"];
        self.hooks.messages(&known, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let (model, system) = (&mut self.model, &self.system);
        match msg.msg_type.as_str() {
            "who" => {
                let place =
                    msg.index("index").and_then(|index| self.places().into_iter().nth(index));
                self.go_to(place.map(|(place, _)| place).unwrap_or_default())
            }
            "find" => {
                model.find = msg.text("value").unwrap_or_default().into();
                if msg.payload.get("submit").is_some() && !model.find.trim().is_empty() {
                    self.look_for()
                } else {
                    self.look_while_typing()
                }
            }
            // Something was added. Its page shows it as soon as it is there.
            "person_add" => {
                let key = msg.text("arg").unwrap_or_default().to_string();
                model.at = Place::Person(key.clone());
                model.find.clear();
                vec![send("os.add_person", json!({ "person": key }))]
            }
            "person_show" => {
                model.find.clear();
                let person = msg.text("person").or(msg.text("arg")).unwrap_or_default();
                self.go_to(Place::Person(person.into()))
            }
            "group_new" => self.go_to(Place::NewGroup),
            "group_make" => {
                let (handle, commands) = model.group.make();
                model.at = Place::Group(handle);
                commands
            }
            "files_changed" | "dir_listed" => model.folders.update(&msg),
            name if name.starts_with("me_") => model.me.update(&msg, system),
            name if name.starts_with("device_") => {
                model.at = Place::You;
                model.devices.update(&msg, system)
            }
            // From the taskbar.
            "space_start" => {
                model.at = Place::Space(0);
                Vec::new()
            }
            name if name.starts_with("space_") => model.spaces.update(&msg, system),
            name if name.starts_with("person_") => match &model.at {
                Place::Person(key) => model.person.update(key, &msg, system),
                _ => Vec::new(),
            },
            name if name.starts_with("group_") => match &model.at {
                Place::Group(handle) => model.group.update(handle, &msg, system),
                _ => model.group.update_new(&msg),
            },
            _ => Vec::new(),
        }
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view(false))
    }

    /// Without what people said to each other.
    fn view_for_agent(&self) -> UiNode {
        self.default_view(true)
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view(true))
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop, Capability::FsRead]
    }

    fn is_private(&self) -> bool {
        true
    }

    fn news(&self) -> usize {
        self.system.circle.news()
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
        self.model.times.learn(&system.circle.talks);
    }
}

impl People {
    fn go_to(&mut self, place: Place) -> Vec<Command> {
        self.model.at = place;
        match &self.model.at {
            Place::Person(key) => vec![send("os.read_person", json!({ "person": key }))],
            // Another computer or another server could know something new.
            Place::You if !self.system.settings.online.server.is_empty() => {
                vec![send("os.github", json!({ "step": "look" }))]
            }
            _ => Vec::new(),
        }
    }

    /// Shows who on the server fits what is in the field so far.
    fn look_while_typing(&mut self) -> Vec<Command> {
        if self.system.settings.online.server.is_empty() {
            return Vec::new();
        }
        if self.model.find.trim().is_empty() {
            if self.model.at == Place::Found {
                self.model.at = Place::You;
            }
            return Vec::new();
        }
        self.model.at = Place::Found;
        vec![send("os.find_person", json!({ "value": self.model.find, "typing": true }))]
    }

    /// Enter in the field: somebody whom the person knows, or else people on the server.
    fn look_for(&mut self) -> Vec<Command> {
        let known = self.places().into_iter().map(|(place, _)| place);
        let is_somebody =
            |it: &Place| matches!(it, Place::Person(_) | Place::Waiting(_) | Place::Group(_));
        if let Some(place) = known.into_iter().find(is_somebody) {
            self.model.find.clear();
            return self.go_to(place);
        }
        self.model.at = Place::Found;
        vec![send("os.find_person", json!({ "value": self.model.find.trim() }))]
    }
}

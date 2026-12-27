//! People: the person's other computers, whom they know, and what they share. A list of pages, and the open
//! one.
//!
//! Each kind of page is a file with a `Model`, which has `update` and `view`. Its messages begin with its
//! name, and [`People::update`] only passes them on.
//!
//! - `devices`: the other computers, on the page `You`. Messages: `device_`
//! - `person`: somebody whom the person knows. Messages: `person_`
//! - `spaces`: what is shared now, and a page for each workspace. Messages: `space_`

mod adding;
mod devices;
mod person;
mod spaces;

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, UiNode, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{button, dim, input, page, row, scroll, split};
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
    devices: devices::Model,
    person: person::Model,
    spaces: spaces::Model,
}

/// The open page.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    #[default]
    You,
    /// By the key of the card.
    Person(String),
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
        self.hooks.messages(&["who", "find"], &self.view())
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
                self.model.at = place.map(|(place, _)| place).unwrap_or_default();
                Vec::new()
            }
            "find" => {
                model.find = msg.text("value").unwrap_or_default().into();
                Vec::new()
            }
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
            name if name.starts_with("person_") => model.person.update(&msg, system),
            _ => Vec::new(),
        }
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
    }
}

impl People {
    /// The pages with their rows in the list.
    fn places(&self) -> Vec<(Place, Row)> {
        let person = |it: &os_core::Contact| {
            let row = Row::new(IconName::Person, &it.card.name);
            (Place::Person(it.card.key.clone()), row)
        };
        let mut places = vec![(Place::You, Row::new(IconName::Computer, tr("You")))];
        places.extend(self.system.circle.contacts.iter().map(person));
        let spaces = self.model.spaces.rows(&self.system).into_iter().enumerate();
        places.extend(spaces.map(|(index, row)| (Place::Space(index), row)));
        places
    }

    fn default_view(&self) -> UiNode {
        let Model { at, find, devices, person, spaces } = &self.model;
        let content = match at {
            Place::You if devices.is_alone() => devices.view(&self.system),
            Place::You => {
                let me = self.system.circle.me.iter().flat_map(person::card);
                me.chain(devices.view(&self.system)).collect()
            }
            Place::Person(key) => person.view(key, &self.system),
            Place::Space(index) => spaces.view(*index, &self.system),
        };
        let places = self.places();
        let selected_index = places.iter().position(|(place, _)| place == at);
        let id = format!("page:{}", selected_index.unwrap_or_default());
        let mut list = UiNode::List {
            selected: None,
            drops: Vec::new(),
            id: "who".into(),
            items: Vec::new(),
            icons: Vec::new(),
            notes: Vec::new(),
            selected_index,
        };
        if let UiNode::List { items, icons, notes, .. } = &mut list {
            for (_, row) in places {
                items.push(row.name);
                icons.push(row.icon);
                notes.push(row.note);
            }
        }
        let tools = row(vec![
            input("find", find, tr("Find somebody, or type their @name")),
            button("device_join", tr("Join…"), true),
        ]);
        let about = dim(tr("People you know, your devices, and what you share"));
        page(tr("People"), 900, 640, vec![tools, split(0.24, list, scroll(&id, content)), about])
    }
}

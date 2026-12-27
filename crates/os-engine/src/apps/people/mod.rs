//! People: who can come to this desktop, and whom the person knows. A list of pages, and the open one. Each
//! page is a file with one function `view`.
//!
//! It is hidden until its pages can do something: other computers of the person, and other people.

mod devices;
mod person;
mod spaces;

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode,
    to_translate, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{column, icon_list, page, scroll, split, text};
use super::{PEOPLE_ID, patches_only};
use crate::lua::LuaHooks;

const SHARED: usize = 1;
const PEOPLE: usize = 2;

/// The names of the pages, with their pictures.
const PAGES: [(IconName, &str); 3] = [
    (IconName::Laptop, to_translate("Devices")),
    (IconName::Share, to_translate("Shared")),
    (IconName::Users, to_translate("People")),
];

#[derive(Default)]
pub struct People {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The open page.
    tab: usize,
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
        self.hooks.messages(&["tab"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        if msg.msg_type == "tab" {
            self.model.tab = msg.index("index").unwrap_or(0);
        }
        Vec::new()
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
    fn default_view(&self) -> UiNode {
        let tab = self.model.tab.min(PAGES.len() - 1);
        let content = match tab {
            SHARED => spaces::view(&self.system),
            PEOPLE => person::view(),
            _ => devices::view(),
        };
        let pages = icon_list("tab", PAGES.map(|(icon, name)| (icon, tr(name).into())), Some(tab));
        let content = column(vec![
            text(tr(PAGES[tab].1), TextStyle::Heading),
            scroll(&format!("page:{tab}"), content),
        ]);
        page(tr("People"), 640, 480, vec![split(0.26, pages, content)])
    }
}

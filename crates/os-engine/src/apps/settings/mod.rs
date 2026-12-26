//! Settings: a list of pages, and the open one. Each page is a file with one function `view`.
//!
//! Most widgets on a page need no code here: a checkbox with the id `os.setting:suggestions` changes
//! that setting by itself. See [`os_core::Settings`].

mod about;
mod agent;
mod appearance;
mod connections;
mod display;
mod privacy;
mod shortcuts;

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode,
    to_translate, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{column, icon_list, page, scroll, send, split, text};
use super::{DRAWER_ID, SETTINGS_ID, patches_only};
use crate::lua::LuaHooks;

/// The page about the agent. The agent box opens it when no agent is connected.
pub const AGENT: usize = 2;
const DISPLAY: usize = 1;
const CONNECTIONS: usize = 3;
pub const SHORTCUTS: usize = 4;
pub const PRIVACY: usize = 5;
/// The pages that the taskbar opens for `Keyboard shortcuts` and `About SalmOS`.
pub const ABOUT: usize = 6;

/// The names of the pages, with their pictures.
const PAGES: [(IconName, &str); 7] = [
    (IconName::Palette, to_translate("Appearance")),
    (IconName::Fit, to_translate("Display")),
    (IconName::Agent, to_translate("Agent")),
    (IconName::Globe, to_translate("Connections")),
    (IconName::Keyboard, to_translate("Shortcuts")),
    (IconName::Lock, to_translate("Privacy")),
    (IconName::Info, to_translate("About")),
];

#[derive(Default)]
pub struct Settings {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// The open page.
    tab: usize,
    /// What the person is writing on the page about the agent.
    drafts: agent::Drafts,
    /// The service that the page about connections shows.
    service: usize,
    /// What the person is doing on the page about shortcuts.
    keys: shortcuts::Draft,
}

impl App for Settings {
    fn id(&self) -> &str {
        SETTINGS_ID
    }

    fn title(&self) -> &str {
        tr("Settings")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["tab", "theme"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "tab" => self.model.tab = msg.index("index").unwrap_or(0),
            appearance::ADD => {
                let import = json!({ "msg_type": "import", "payload": { "open": true } });
                let open = json!({ "app": DRAWER_ID, "reuse": true, "message": import });
                return vec![send("os.open", open)];
            }
            appearance::LANGUAGE => {
                let index = msg.index("index");
                return index.map(appearance::change_language).into_iter().collect();
            }
            "theme" => {
                let id = msg.text("arg").or_else(|| msg.text("id"));
                return id.map(|id| send("os.theme", json!({ "id": id }))).into_iter().collect();
            }
            _ if self.model.tab == DISPLAY => return display::update(&self.system, &msg),
            _ if self.model.tab == CONNECTIONS => {
                return connections::update(&mut self.model.service, &self.system, &msg);
            }
            _ if self.model.tab == SHORTCUTS => {
                return shortcuts::update(&mut self.model.keys, &self.system, &msg);
            }
            _ => return agent::update(&mut self.model.drafts, &self.system, &msg),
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

impl Settings {
    fn default_view(&self) -> UiNode {
        let tab = self.model.tab.min(PAGES.len() - 1);
        let content = match tab {
            DISPLAY => display::view(&self.system),
            AGENT => agent::view(&self.model.drafts, &self.system),
            CONNECTIONS => connections::view(self.model.service, &self.system),
            SHORTCUTS => shortcuts::view(&self.model.keys, &self.system),
            PRIVACY => privacy::view(&self.system),
            ABOUT => about::view(&self.system),
            _ => appearance::view(&self.system),
        };
        let pages = icon_list("tab", PAGES.map(|(icon, name)| (icon, tr(name).into())), Some(tab));
        let content = column(vec![
            text(tr(PAGES[tab].1), TextStyle::Heading),
            scroll(&format!("page:{tab}"), content),
        ]);
        page(tr("Settings"), 740, 584, vec![split(0.24, pages, content)])
    }
}

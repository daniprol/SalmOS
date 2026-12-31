//! Settings: a list of pages, and the open one. Each page is a file with one function `view`.
//!
//! Most widgets on a page need no code here: a checkbox with the id `os.setting:clipboard` changes
//! that setting by itself. See [`os_core::Settings`].

mod about;
mod about_you;
mod agent;
mod agent_key;
mod appearance;
mod display;
mod other_agents;
mod outside;
mod privacy;
mod shortcuts;

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode,
    to_translate, tr,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{column, icon_list, open_app, page, scroll, send, split, text};
use super::{DRAWER_ID, SETTINGS_ID, patches_only};
use crate::lua::LuaHooks;

/// The page about the agent. The agent box opens it when no agent is connected.
pub const AGENT: usize = 2;
const DISPLAY: usize = 1;
/// The page that the person writes for the agent. `system_prompt.md` has this number too.
pub(crate) const ABOUT_YOU: usize = 3;
pub const SHORTCUTS: usize = 4;
pub const PRIVACY: usize = 5;
/// The pages that the taskbar opens for `Keyboard shortcuts` and `About SalmOS`.
pub const ABOUT: usize = 6;

/// The names of the pages, with their pictures.
const PAGES: [(IconName, &str); 7] = [
    (IconName::Palette, to_translate("Appearance")),
    (IconName::Fit, to_translate("Display")),
    (IconName::Agent, to_translate("Agent")),
    (IconName::Person, to_translate("About you")),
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
    /// What the person is writing about themselves, until it is saved.
    about_you: Option<String>,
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
                return vec![open_app(DRAWER_ID, "import", json!({ "open": true }), true)];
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
            _ if self.model.tab == ABOUT_YOU => {
                return about_you::update(&mut self.model.about_you, &msg);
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
            ABOUT_YOU => about_you::view(self.model.about_you.as_deref(), &self.system),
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

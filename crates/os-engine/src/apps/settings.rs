//! Settings: the theme, and what SalmOS is.

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{
    button, column, dim, input, main_button, row, send, split, tabs, text, window,
};
use super::{SETTINGS_ID, patches_only};
use crate::lua::LuaHooks;

/// The index of the page that the menu bar opens for `About SalmOS`.
pub const ABOUT: usize = 1;

const WHAT_IT_IS: &str = "A desktop where every window is live data. You see widgets, and AI \
                          agents read and use the same ones. Tell any window what to change in \
                          the line at its bottom.";
const KEYS: [(&str, &str); 6] = [
    ("Ctrl+K", "Tell the agent what to change"),
    ("Tab", "Accept a suggestion"),
    ("Ctrl+Z", "Undo anything"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+W", "Close the window"),
    ("F6, Ctrl+Tab", "Next window"),
];

#[derive(Default)]
pub struct Settings {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

/// Which page is open, and the widgets that show what a theme looks like.
#[derive(Default, Serialize)]
struct Model {
    tab: usize,
    sample_text: String,
    sample_check: bool,
    sample_choice: usize,
}

impl App for Settings {
    fn id(&self) -> &str {
        SETTINGS_ID
    }

    fn title(&self) -> &str {
        "Settings"
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        ["tab", "theme"].map(String::from).to_vec()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let index = msg.index("index").unwrap_or(0);
        match msg.msg_type.as_str() {
            "tab" => self.model.tab = index,
            "theme" => {
                let theme = self.system.themes.get(index);
                let switch = theme.map(|(id, _)| send("os.theme", json!({ "id": id })));
                return switch.into_iter().collect();
            }
            "sample_text" => self.model.sample_text = msg.text("value").unwrap_or_default().into(),
            "sample_check" => self.model.sample_check = msg.payload["checked"] == true,
            "sample_choice" => self.model.sample_choice = index,
            _ => {}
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
        let page = if self.model.tab == ABOUT { about() } else { self.themes() };
        window("Settings", 360, 316, vec![tabs(&["Themes", "About"], self.model.tab, page)])
    }

    fn themes(&self) -> Vec<UiNode> {
        let themes = &self.system.themes;
        let list = UiNode::List {
            id: "theme".into(),
            items: themes.iter().map(|(_, name)| name.clone()).collect(),
            selected_index: themes.iter().position(|(id, _)| *id == self.system.theme),
        };
        vec![split(0.42, list, self.sample())]
    }

    /// The most common widgets, to judge a theme by. They work, but do nothing.
    fn sample(&self) -> UiNode {
        let choice = UiNode::Radio {
            id: "sample_choice".into(),
            options: vec!["Coffee".into(), "Tea".into()],
            selected_index: self.model.sample_choice,
        };
        let check = UiNode::Checkbox {
            done_style: false,
            id: "sample_check".into(),
            label: "With milk".into(),
            checked: self.model.sample_check,
        };
        let children = vec![
            input("sample_text", &self.model.sample_text, "Type here"),
            choice,
            check,
            UiNode::Progress { value: 62.0, max: 100.0 },
            row(vec![main_button("sample", "Order", true), button("sample", "Cancel", true)]),
        ];
        UiNode::Group { label: "Try it".into(), children }
    }
}

fn about() -> Vec<UiNode> {
    let logo = UiNode::Icon { id: "logo".into(), name: IconName::Agent, label: String::new() };
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let mut children = vec![
        row(vec![logo, column(vec![text("SalmOS", TextStyle::Heading), dim(version)])]),
        text(WHAT_IT_IS, TextStyle::Normal),
    ];
    children.push(UiNode::Table {
        icons: Vec::new(),
        id: "keys".into(),
        headers: vec!["Keys".into(), "What they do".into()],
        rows: KEYS.map(|(keys, action)| vec![keys.into(), action.into()]).to_vec(),
        selected_index: None,
    });
    children
}

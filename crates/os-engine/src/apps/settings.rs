//! Settings: the look of the desktop, the agent, and what SalmOS is.

use os_core::{
    App, AppState, Capability, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{column, dim, row, scroll, send, tabs, text, window};
use super::{SETTINGS_ID, patches_only};
use crate::lua::LuaHooks;

/// The page about the agent. The agent box opens it when no agent is connected.
const AGENT: usize = 1;
/// The page that the taskbar opens for `About SalmOS`.
pub const ABOUT: usize = 2;

/// The built-in themes that look like old computers. Every other one is modern, or the person's own.
const OLD: [&str; 8] =
    ["win95", "win31", "classic_mac", "platinum", "nextstep", "workbench", "beos", "dos"];
const MODERN: [&str; 9] = [
    "aurora",
    "salmon",
    "salmon_dark",
    "studio",
    "midnight",
    "bloom",
    "pop",
    "mocha",
    "high_contrast",
];

/// What to type in a terminal to start SalmOS with an agent.
const WAYS_TO_CONNECT: [(&str, &str); 3] = [
    ("To try it, without a key:", "salmos --brain demo"),
    (
        "Claude, with a key for the Anthropic API:",
        "export ANTHROPIC_API_KEY=...\nsalmos --brain http",
    ),
    (
        "A model on your own computer, for example with Ollama:",
        "export SALMOS_BRAIN_URL=http://localhost:11434/v1\nexport SALMOS_MODEL=qwen3\n\
         salmos --brain http",
    ),
];

const WHAT_IT_IS: &str = "A desktop where every window is live data. You see widgets, and AI \
                          agents read and use the same ones. Press Ctrl+K and tell the agent \
                          what to change, in any window.";
const KEYS: [(&str, &str); 6] = [
    ("Ctrl+K", "Ask the agent"),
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

#[derive(Default, Serialize)]
struct Model {
    /// The open page.
    tab: usize,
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
        self.hooks.messages(&["tab", "theme"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "tab" => self.model.tab = msg.index("index").unwrap_or(0),
            "theme" => {
                let id = msg.text("arg").or_else(|| msg.text("id"));
                return id.map(|id| send("os.theme", json!({ "id": id }))).into_iter().collect();
            }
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
        let page = match self.model.tab {
            AGENT => vec![scroll("agent_page", self.agent())],
            ABOUT => about(),
            _ => vec![scroll("theme_page", self.themes())],
        };
        let labels = ["Themes", "Agent", "About"];
        window("Settings", 420, 300, vec![tabs(&labels, self.model.tab, page)])
    }

    /// A picture of every theme. A click on one changes the desktop at once.
    fn themes(&self) -> Vec<UiNode> {
        let is_own = |id: &str| !MODERN.contains(&id) && !OLD.contains(&id);
        let groups = [
            ("Modern", self.previews(&|id| MODERN.contains(&id))),
            ("The 80s and 90s", self.previews(&|id| OLD.contains(&id))),
            ("Your own", self.previews(&is_own)),
        ];
        let shown = groups.into_iter().filter(|(_, previews)| !previews.is_empty());
        shown
            .flat_map(|(title, children)| {
                [dim(title), UiNode::Grid { cols: 3, gap: None, children }]
            })
            .collect()
    }

    fn previews(&self, belongs: &dyn Fn(&str) -> bool) -> Vec<UiNode> {
        let themes = self.system.themes.iter().filter(|(id, _)| belongs(id));
        let preview = |(id, name): &(String, String)| UiNode::Preview {
            id: format!("theme:{id}"),
            theme: id.clone(),
            label: name.clone(),
            selected: *id == self.system.theme,
        };
        themes.map(preview).collect()
    }

    /// Whether there is an agent, and how to get one.
    fn agent(&self) -> Vec<UiNode> {
        let (title, words, other) = match &self.system.agent {
            Some(name) => (
                "The agent is ready",
                format!("It is {name}. Press Ctrl+K and tell it what to do."),
                "To use another one, close SalmOS and start it like this in a terminal:",
            ),
            None => (
                "No agent is connected",
                "The agent is a language model. It can change your apps, make new ones, and work with \
                 your files. All the rest works without it."
                    .into(),
                "To connect one, close SalmOS and start it like this in a terminal:",
            ),
        };
        let mut children = vec![
            text(title, TextStyle::Heading),
            text(words, TextStyle::Normal),
            text(other, TextStyle::Normal),
        ];
        for (when, commands) in WAYS_TO_CONNECT {
            children.push(UiNode::Separator);
            children.push(text(when, TextStyle::Normal));
            children.push(text(commands, TextStyle::Mono));
        }
        children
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

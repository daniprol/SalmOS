//! The menu bar at the top of the desktop.
//!
//! [`OsBar::menus`] is the only place that knows what is in the menus. The view shows the
//! labels, and `update` runs the commands of the item that was chosen.

use os_core::ui::ASK_THE_AGENT;
use os_core::{
    App, AppState, Capability, Command, Message, OsError, SystemInfo, UiNode, WindowInfo,
};
use serde_json::{Value, json};

use super::history::{Moment, moments};
use super::settings::ABOUT;
use super::widgets::{dim, row, send_to, shorten, window};
use super::{HISTORY_ID, SETTINGS_ID, patches_only};
use crate::desktop::{BAR_ID, DESKTOP_ID};
use crate::lua::LuaHooks;

/// The themes that start a new part of the Theme menu: the old computers after the modern
/// looks, and then the one for people who need more contrast.
const THEME_GROUPS: [&str; 2] = ["win95", "high_contrast"];
const MAX_LABEL: usize = 32;

#[derive(Default)]
pub struct OsBar {
    system: SystemInfo,
    hooks: LuaHooks,
}

struct Menu {
    id: &'static str,
    label: &'static str,
    items: Vec<Item>,
}

struct Item {
    label: String,
    /// Empty for a dividing line, and for text that only informs.
    commands: Vec<Command>,
}

impl App for OsBar {
    fn id(&self) -> &str {
        BAR_ID
    }

    fn title(&self) -> &str {
        "Menu bar"
    }

    fn state_json(&self) -> Value {
        json!({})
    }

    fn available_messages(&self) -> Vec<String> {
        let names: Vec<&str> = self.menus().iter().map(|menu| menu.id).collect();
        self.hooks.messages(&names, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let menu = self.menus().into_iter().find(|menu| menu.id == msg.msg_type);
        let item = menu
            .zip(msg.index("index"))
            .and_then(|(menu, index)| menu.items.into_iter().nth(index));
        item.map(|item| item.commands).unwrap_or_default()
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

impl OsBar {
    fn default_view(&self) -> UiNode {
        let as_widget = |menu: Menu| UiNode::Menu {
            id: menu.id.into(),
            label: menu.label.into(),
            items: menu.items.into_iter().map(|item| item.label).collect(),
        };
        let mut children: Vec<UiNode> = self.menus().into_iter().map(as_widget).collect();
        children.push(dim(self.front().map_or("Desktop", |window| &window.title)));
        window("Menu bar", 0, 0, vec![row(children)])
    }

    fn menus(&self) -> Vec<Menu> {
        vec![
            Menu { id: "salmos", label: "SalmOS", items: self.salmos_items() },
            Menu { id: "apps", label: "Apps", items: self.app_items() },
            Menu { id: "windows", label: "Windows", items: self.window_items() },
            Menu { id: "edit", label: "Edit", items: self.edit_items() },
            Menu { id: "theme", label: "Theme", items: self.theme_items() },
        ]
    }

    fn salmos_items(&self) -> Vec<Item> {
        vec![
            item("About SalmOS", show(SETTINGS_ID, ABOUT)),
            item(ASK_THE_AGENT, Vec::new()),
            divider(),
            item("Settings", show(SETTINGS_ID, 0)),
            item("History", show(HISTORY_ID, 0)),
        ]
    }

    fn app_items(&self) -> Vec<Item> {
        let open = |id: &str| vec![send_to(DESKTOP_ID, "os.open", json!({ "app": id }))];
        self.system.apps.iter().map(|app| item(&app.title, open(&app.id))).collect()
    }

    /// `Close window` comes first, so that it stays in its place when windows come and go.
    fn window_items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        if let Some(front) = self.front() {
            items.push(item("Close window", vec![send_to(&front.id, "os.close", json!({}))]));
            items.push(divider());
        }
        let mut windows: Vec<_> = self.system.windows.iter().collect();
        windows.sort_by_key(|window| &window.id);
        for (index, window) in windows.iter().enumerate() {
            let same = windows[..index].iter().filter(|other| other.title == window.title);
            items.push(window_item(window, same.count() + 1));
        }
        if items.is_empty() {
            items.push(item("No open windows", Vec::new()));
        }
        items
    }

    /// The front window gets the message, so that it shows the error if this fails.
    fn edit_items(&self) -> Vec<Item> {
        let target = self.front().map_or(DESKTOP_ID, |window| &window.id);
        let (moments, position) = (moments(&self.system), self.system.position);
        // A moment has the label of the step before it.
        let undone = moments.iter().find(|moment| position > 0 && moment.position >= position);
        let redone = moments.iter().find(|moment| moment.position > position);
        let choice = |name: &str, action: &str, moment: Option<&Moment>| match moment {
            Some(moment) => {
                let command = send_to(target, &format!("os.{action}"), json!({}));
                item(&format!("{name} {}", shorten(&moment.label, MAX_LABEL)), vec![command])
            }
            None => item(&format!("Nothing to {action}"), Vec::new()),
        };
        vec![choice("Undo", "undo", undone), choice("Redo", "redo", redone)]
    }

    fn theme_items(&self) -> Vec<Item> {
        let mut items = Vec::new();
        for (id, name) in &self.system.themes {
            if THEME_GROUPS.contains(&id.as_str()) && !items.is_empty() {
                items.push(divider());
            }
            let switch = send_to(DESKTOP_ID, "os.theme", json!({ "id": id }));
            items.push(item(&marked(name, *id == self.system.theme), vec![switch]));
        }
        items
    }

    fn front(&self) -> Option<&WindowInfo> {
        self.system.windows.iter().find(|window| window.focused)
    }
}

/// Shows a page of a system app, in the window that is open already if there is one.
fn show(app_id: &str, tab: usize) -> Vec<Command> {
    let message = json!({ "msg_type": "tab", "payload": { "index": tab } });
    let payload = json!({ "app": app_id, "reuse": true, "message": message });
    vec![send_to(DESKTOP_ID, "os.open", payload)]
}

/// The second of the open Notes windows is called `Notes 2`, whatever its id is.
fn window_item(window: &WindowInfo, number: usize) -> Item {
    let mut label = window.title.clone();
    if number > 1 {
        label = format!("{label} {number}");
    }
    if window.minimized {
        label.push_str(" (hidden)");
    }
    let focus = send_to(&window.id, "os.focus", json!({}));
    item(&marked(&label, window.focused), vec![focus])
}

fn marked(label: &str, is_current: bool) -> String {
    if is_current { format!("• {label}") } else { format!("  {label}") }
}

fn item(label: &str, commands: Vec<Command>) -> Item {
    Item { label: label.into(), commands }
}

fn divider() -> Item {
    item("-", Vec::new())
}

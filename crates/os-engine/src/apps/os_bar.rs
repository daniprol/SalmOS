//! The taskbar: the SalmOS menu, a button for each window, undo and redo. The Ask button and the
//! clock at its end are not part of the app, so that no patch can remove or fake them.

use os_core::ui::window_button_id;
use os_core::{
    App, AppInfo, AppState, ButtonKind, Capability, Command, IconName, Message, OsError, Space,
    SystemInfo, UiNode, WindowInfo, tr, tr_with,
};
use serde_json::{Value, json};

use super::history::{Moment, moments};
use super::settings::{ABOUT, SHORTCUTS};
use super::widgets::{dim, row, send_to, shorten, window};
use super::{HISTORY_ID, PEOPLE_ID, SETTINGS_ID, patches_only};
use crate::desktop::{BAR_ID, DESKTOP_ID};
use crate::lua::LuaHooks;

/// The most of a change's name that a tooltip shows.
const MAX_LABEL: usize = 40;
/// These come after a line in the menu, because they are about the desktop itself.
const SYSTEM_APPS: [&str; 2] = [SETTINGS_ID, HISTORY_ID];

#[derive(Default)]
pub struct OsBar {
    system: SystemInfo,
    hooks: LuaHooks,
}

struct Item {
    label: String,
    icon: IconName,
    /// Empty for the dividing line.
    commands: Vec<Command>,
}

impl App for OsBar {
    fn id(&self) -> &str {
        BAR_ID
    }

    fn title(&self) -> &str {
        tr("Taskbar")
    }

    fn state_json(&self) -> Value {
        json!({})
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["salmos", "space", "window", "undo", "redo"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        // The front window gets undo and redo, so that it shows the error if this fails.
        let front = self.front().map_or(DESKTOP_ID, |window| &window.id);
        match msg.msg_type.as_str() {
            "salmos" => {
                let item = msg.index("index").and_then(|index| self.menu().into_iter().nth(index));
                item.map(|item| item.commands).unwrap_or_default()
            }
            "window" => {
                let id = msg.text("arg").or_else(|| msg.text("id")).unwrap_or_default();
                let action = if id == front { "os.minimize" } else { "os.focus" };
                vec![send_to(id, action, json!({}))]
            }
            "space" => {
                let index = msg.index("index").unwrap_or_default();
                let spaces = &self.system.spaces;
                match index.checked_sub(1).map(|index| spaces.get(index)) {
                    None => vec![send_to(DESKTOP_ID, "os.go_space", json!({}))],
                    Some(Some(space)) => {
                        vec![send_to(DESKTOP_ID, "os.go_space", json!({ "id": space.id }))]
                    }
                    Some(None) => show(PEOPLE_ID, "space_start", json!({})),
                }
            }
            "undo" => vec![send_to(front, "os.undo", json!({}))],
            "redo" => vec![send_to(front, "os.redo", json!({}))],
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

impl OsBar {
    fn default_view(&self) -> UiNode {
        let (items, icons) = self.menu().into_iter().map(|item| (item.label, item.icon)).unzip();
        let menu = UiNode::Menu { id: "salmos".into(), label: "SalmOS".into(), items, icons };
        let mut children = vec![menu];
        children.extend(self.spaces());
        let mut windows: Vec<_> = self.system.windows.iter().filter(|it| !it.away).collect();
        // They stay in their places when another one comes to the front.
        windows.sort_by_key(|window| &window.id);
        children.extend(windows.into_iter().map(window_button));

        children.extend(self.people());
        let (moments, position) = (moments(&self.system), self.system.position);
        // A moment has the label of the step before it.
        let undone = moments.iter().find(|moment| position > 0 && moment.position >= position);
        let redone = moments.iter().find(|moment| moment.position > position);
        children.push(step_button("undo", IconName::Undo, undone));
        children.push(step_button("redo", IconName::Redo, redone));
        window(tr("Taskbar"), 0, 0, vec![row(children)])
    }

    /// The choice of what is on the screen. Whoever has no workspace doesn't see it.
    fn spaces(&self) -> Option<UiNode> {
        let SystemInfo { spaces, space, .. } = &self.system;
        let news = |space: &Space| -> usize {
            let windows =
                self.system.windows.iter().filter(|it| it.away && space.windows.contains(&it.id));
            windows.map(|window| window.news).sum()
        };
        let names = spaces.iter().map(|space| match news(space) {
            0 => space.name.clone(),
            count => format!("{} ({count})", space.name),
        });
        let first = [tr("My desktop").to_string()].into_iter();
        let selected = spaces.iter().position(|it| Some(&it.id) == space.as_ref());
        (!spaces.is_empty()).then(|| UiNode::Select {
            id: "space".into(),
            options: first.chain(names).chain([tr("New workspace…").to_string()]).collect(),
            selected_index: selected.map_or(0, |index| index + 1),
        })
    }

    /// Who else is in the workspace, such as `With Marta (Trip plan), Kenji`.
    fn people(&self) -> Option<UiNode> {
        let here =
            self.system.spaces.iter().find(|it| Some(&it.id) == self.system.space.as_ref())?;
        let title = |id: &String| self.system.windows.iter().find(|window| window.id == *id);
        let names = here.people.iter().map(|(name, at)| match at.as_ref().and_then(title) {
            Some(window) => format!("{name} ({})", window.title),
            None => name.clone(),
        });
        let names: Vec<String> = names.collect();
        let words = tr_with("With {names}", &[("names", &names.join(", "))]);
        (!names.is_empty()).then(|| dim(shorten(&words, MAX_LABEL)))
    }

    fn menu(&self) -> Vec<Item> {
        let is_system = |app: &&AppInfo| SYSTEM_APPS.contains(&app.id.as_str());
        let apps = self.system.apps.iter().filter(|app| !is_system(app));
        let open = |app: &AppInfo| vec![send_to(DESKTOP_ID, "os.open", json!({ "app": app.id }))];
        let mut items: Vec<Item> = apps.map(|app| item(&app.title, app.icon, open(app))).collect();
        items.push(item("-", IconName::Menu, Vec::new()));
        items.push(item(tr("Settings"), IconName::Gear, tab(SETTINGS_ID, 0)));
        items.push(item(tr("History"), IconName::Clock, tab(HISTORY_ID, 0)));
        items.push(item(tr("Keyboard shortcuts"), IconName::Keyboard, tab(SETTINGS_ID, SHORTCUTS)));
        items.push(item(tr("About SalmOS"), IconName::Salmos, tab(SETTINGS_ID, ABOUT)));
        items
    }

    fn front(&self) -> Option<&WindowInfo> {
        self.system.windows.iter().find(|window| window.focused)
    }
}

/// Shows a page of a system app, in the window that is open already if there is one.
fn tab(app_id: &str, index: usize) -> Vec<Command> {
    show(app_id, "tab", json!({ "index": index }))
}

fn show(app_id: &str, msg_type: &str, payload: Value) -> Vec<Command> {
    let message = json!({ "msg_type": msg_type, "payload": payload });
    let payload = json!({ "app": app_id, "reuse": true, "message": message });
    vec![send_to(DESKTOP_ID, "os.open", payload)]
}

fn window_button(window: &WindowInfo) -> UiNode {
    let kind = if window.minimized { ButtonKind::Plain } else { ButtonKind::Normal };
    let mut button = UiNode::button(&window_button_id(&window.id), &window.title, kind);
    if let UiNode::Button { icon, tip, active, .. } = &mut button {
        *icon = Some(window.icon);
        *tip = window.title.clone();
        *active = window.focused;
    }
    button
}

/// Undo or redo. The tip says what it would change.
fn step_button(action: &str, icon: IconName, moment: Option<&Moment>) -> UiNode {
    let (name, nothing) = match action {
        "undo" => (tr("Undo"), tr("Nothing to undo")),
        _ => (tr("Redo"), tr("Nothing to redo")),
    };
    let tip = match moment {
        Some(moment) => format!("{name} {}", moment.for_tip(MAX_LABEL)),
        None => nothing.into(),
    };
    UiNode::icon_button(action, icon, &tip, moment.is_some())
}

fn item(label: &str, icon: IconName, commands: Vec<Command>) -> Item {
    Item { label: label.into(), icon, commands }
}

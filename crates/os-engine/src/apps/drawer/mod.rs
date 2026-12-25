//! The app drawer: the apps that an agent made and that the person kept. They can be opened, get
//! tags, be written to a file for somebody else, and come from such a file.
//!
//! The app only asks. The OS keeps the apps, and tells what is there through `observe`.

mod importing;
mod view;

use os_core::{App, AppState, Capability, Command, Message, OsError, SavedApp, SystemInfo, UiNode};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{send, send_to};
use super::{DRAWER_ID, patches_only};
use crate::lua::LuaHooks;
use importing::Importing;

#[derive(Default)]
pub struct Drawer {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// Only the apps with this tag are showing.
    tag: Option<String>,
    /// The id of the selected app.
    selected: Option<String>,
    /// The tags of the selected app while the person changes them.
    new_tags: Option<String>,
    /// What the last action did.
    news: String,
    /// While the person chooses a file, it is shown instead of the apps.
    importing: Option<Importing>,
}

impl App for Drawer {
    fn id(&self) -> &str {
        DRAWER_ID
    }

    fn title(&self) -> &str {
        "App drawer"
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let names = [
            "tag",
            "pick",
            "open",
            "save",
            "edit_tags",
            "tags",
            "export",
            "remove",
            "import",
            "file",
            "add",
        ];
        self.hooks.messages(&names, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let replaced = self.hooks.update(&self.state_json(), &msg);
        replaced.unwrap_or_else(|| self.change(&msg))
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

    /// `FsRead` is for the files that can be imported.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop, Capability::FsRead]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
        let is_there = |id: &String| system.saved_apps.iter().any(|app| app.info.id == *id);
        if !self.model.selected.as_ref().is_some_and(is_there) {
            (self.model.selected, self.model.new_tags) = (None, None);
        }
        if self.model.tag.as_ref().is_some_and(|tag| !self.all_tags().contains(tag)) {
            self.model.tag = None;
        }
    }
}

impl Drawer {
    fn change(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        let is_answer = matches!(msg.msg_type.as_str(), "files_found" | "file_read");
        if !is_answer {
            self.model.news.clear();
        }
        match msg.msg_type.as_str() {
            "tag" => {
                let tag = index.and_then(|index| index.checked_sub(1));
                self.model.tag = tag.and_then(|index| self.all_tags().into_iter().nth(index));
            }
            "pick" => {
                let app = index.and_then(|index| self.shown().nth(index));
                self.model.selected = app.map(|app| app.info.id.clone());
                self.model.new_tags = None;
                if msg.payload.get("open").is_some() {
                    return self.open();
                }
            }
            "open" => return self.open(),
            "save" => {
                let window = msg.text("arg").unwrap_or_default();
                return vec![send_to(window, "os.save_app", json!({}))];
            }
            "edit_tags" => {
                let tags = self.selected().map(|app| app.tags.join(", "));
                self.model.new_tags = if self.model.new_tags.is_none() { tags } else { None };
            }
            "tags" => {
                self.model.new_tags = msg.text("value").map(String::from);
                if msg.payload.get("submit").is_some() {
                    let tags = self.model.new_tags.take();
                    return self.about_selected("os.tag_app", json!({ "tags": tags }));
                }
            }
            "export" => return self.about_selected("os.export_app", json!({})),
            "remove" => return self.about_selected("os.remove_app", json!({})),
            "file_written" => {
                let path = msg.text("path").unwrap_or_default();
                self.model.news = format!("Written to {path}. Give that file to anybody");
            }
            _ => return self.model.import(msg),
        }
        Vec::new()
    }

    fn open(&self) -> Vec<Command> {
        self.about_selected("os.open", json!({ "reuse": true }))
    }

    /// A message to the OS about the selected app.
    fn about_selected(&self, msg_type: &str, mut payload: Value) -> Vec<Command> {
        let Some(app) = self.selected() else { return Vec::new() };
        payload["app"] = json!(app.info.id);
        vec![send(msg_type, payload)]
    }

    fn selected(&self) -> Option<&SavedApp> {
        let id = self.model.selected.as_ref()?;
        self.system.saved_apps.iter().find(|app| app.info.id == *id)
    }

    /// The apps with the chosen tag.
    fn shown(&self) -> impl Iterator<Item = &SavedApp> {
        let has_tag =
            |app: &&SavedApp| self.model.tag.as_ref().is_none_or(|t| app.tags.contains(t));
        self.system.saved_apps.iter().filter(has_tag)
    }

    fn all_tags(&self) -> Vec<String> {
        let apps = self.system.saved_apps.iter();
        let mut tags: Vec<String> = apps.flat_map(|app| app.tags.clone()).collect();
        tags.sort_by_key(|tag| tag.to_lowercase());
        tags.dedup();
        tags
    }
}

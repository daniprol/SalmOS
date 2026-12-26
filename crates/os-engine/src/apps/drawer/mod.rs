//! The app drawer: the apps that an agent made and that the person kept. They can be opened, get
//! tags, be written to a file for somebody else, and come from such a file or from a link to one.
//!
//! The app only asks. The OS keeps the apps, and tells what is there through `observe`.

mod choosing;
mod importing;
mod view;

use os_core::{
    App, AppState, Capability, Command, Message, OsError, SavedApp, SystemInfo, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{send, send_to};
use super::{DRAWER_ID, patches_only};
use crate::lua::LuaHooks;
use choosing::{Item, Shelf};
use importing::{Importing, is_answer};

#[derive(Default)]
pub struct Drawer {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    /// What the person chose at the side. Without a choice, the OS shows what is there.
    shelf: Option<Shelf>,
    /// Only the apps with these words in their name or a tag are showing.
    words: String,
    /// The id of the chosen app, or of the window when it isn't saved.
    selected: Option<String>,
    /// The tags that the person is typing, and the id of the app that they are for.
    new_tags: Option<(String, String)>,
    /// What the last action did.
    news: String,
    /// The next app that is new in the drawer gets selected.
    #[serde(skip)]
    expects_app: bool,
    /// While the person chooses a file, it is shown instead of the apps.
    importing: Option<Importing>,
}

impl App for Drawer {
    fn id(&self) -> &str {
        DRAWER_ID
    }

    fn title(&self) -> &str {
        tr("App drawer")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        let names = [
            "shelf", "find", "pick", "open", "tags", "pin", "export", "remove", "show", "save",
            "import", "file", "link", "add",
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

    /// `FsRead` and `Web` are for the apps that can be imported.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop, Capability::FsRead, Capability::Web]
    }

    fn observe(&mut self, system: &SystemInfo) {
        let is_new = |app: &&SavedApp| {
            self.system.saved_apps.iter().all(|known| known.info.id != app.info.id)
        };
        if self.model.expects_app
            && let Some(app) = system.saved_apps.iter().find(is_new)
        {
            self.model.selected = Some(app.info.id.clone());
            (self.model.shelf, self.model.expects_app) = (Some(Shelf::All), false);
            self.model.words.clear();
        }
        self.system = system.clone();
    }
}

impl Drawer {
    fn change(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        let is_answer = is_answer(&msg.msg_type);
        if !is_answer {
            self.model.news.clear();
        }
        match msg.msg_type.as_str() {
            "shelf" => {
                self.model.new_tags = None;
                self.model.shelf = index.and_then(|index| self.shelves().into_iter().nth(index));
                self.model.selected = None;
            }
            "find" if msg.payload.get("submit").is_some() => return self.open(),
            "find" => self.model.words = msg.text("value").unwrap_or_default().into(),
            "pick" => {
                let item = index.and_then(|index| self.shown().into_iter().nth(index));
                (self.model.selected, self.model.new_tags) = (item.map(|it| it.id().into()), None);
                if msg.payload.get("open").is_some() {
                    return self.open();
                }
            }
            "open" | "show" => return self.open(),
            "save" => {
                if let Some(Item::Window(window)) = self.selected() {
                    let save = send_to(&window.id, "os.save_app", json!({}));
                    self.model.expects_app = true;
                    return vec![save];
                }
            }
            "tags" => {
                let tags = msg.text("value").unwrap_or_default().to_string();
                if msg.payload.get("submit").is_some() {
                    self.model.new_tags = None;
                    return self.about_app("os.tag_app", json!({ "tags": tags }));
                }
                let id = self.selected().map(|item| item.id().to_string());
                self.model.new_tags = id.map(|id| (id, tags));
            }
            "pin" => {
                let Some(Item::App(app)) = self.selected() else { return Vec::new() };
                let pin = send("os.pin", json!({ "arg": format!("os.open:{}", app.info.id) }));
                self.model.news = tr("It is on the desktop now").into();
                return vec![pin];
            }
            "export" => return self.about_app("os.export_app", json!({})),
            "remove" => return self.about_app("os.remove_app", json!({})),
            "file_written" => {
                let path = msg.text("path").unwrap_or_default();
                self.model.news = tr_with(
                    "Written to {path}. Send that file, or put it on a website and send the link",
                    &[("path", &path)],
                );
            }
            _ => return self.model.import(msg),
        }
        Vec::new()
    }

    /// Opens the selected app, or shows its window.
    fn open(&self) -> Vec<Command> {
        match self.selected() {
            Some(Item::Window(window)) => vec![send_to(&window.id, "os.focus", json!({}))],
            _ => self.about_app("os.open", json!({ "reuse": true })),
        }
    }

    /// A message to the OS about the selected app.
    fn about_app(&self, msg_type: &str, mut payload: Value) -> Vec<Command> {
        let Some(Item::App(app)) = self.selected() else { return Vec::new() };
        payload["app"] = json!(app.info.id);
        vec![send(msg_type, payload)]
    }
}

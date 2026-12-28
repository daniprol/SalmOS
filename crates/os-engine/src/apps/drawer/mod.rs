//! The app drawer: the apps that an agent made and that the person kept, and those of other people. They
//! can be opened, get tags, and go to somebody else.
//!
//! - `choosing`: the shelves at the side, and which app is selected.
//! - `view`: the frame of the window, with the field for words and addresses.
//! - `mine`: the apps on a shelf, and everything about the selected one.
//! - `importing` and `page`: an app or theme from somebody else, before the person gets it.
//! - `updates`: new versions of the apps.
//! - `checked` and `reviewed`: the mark of SalmOS on a version, and what the person's agent found in its code.
//! - `looked`: two short lists with both of them, and with what an app may do.
//! - `skills`: what the agent knows how to do. `adding_skills` has the ways to a new one, and `skill_page` its page
//!   before the person gets it.
//! - `sharing`: the ways in which an app leaves this computer.
//! - `connections`: the shelf with services and programs that the agent and apps can use.
//! - `market`, `agora` and `publish`: Agora, the marketplace.
//!
//! The app only asks. The OS keeps the apps, and tells what is there through `observe`.

mod adding_skills;
mod agora;
mod checked;
mod choosing;
mod connections;
pub(crate) mod importing;
mod looked;
mod market;
mod mine;
mod page;
mod publish;
mod reviewed;
mod sharing;
mod skill_page;
mod skill_text;
mod skills;
mod updates;
mod view;

use std::collections::BTreeMap;

use os_core::package::Address;
use os_core::{
    App, AppState, Capability, Command, Message, OsError, SavedApp, SystemInfo, UiNode, tr, tr_with,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{send, send_to};
use super::{DRAWER_ID, patches_only};
use crate::lua::LuaHooks;
use crate::skills::is_place;
use agora::Agora;
use choosing::{Item, Shelf};
use connections::Connections;
use importing::{Importing, is_answer};
use publish::Publish;
use sharing::Sharing;
use skills::Skills;
use updates::Updating;

#[derive(Default)]
pub struct Drawer {
    model: Model,
    system: SystemInfo,
    /// The local time of each moment that a page shows.
    times: BTreeMap<u64, String>,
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
    /// While the person looks at something from somebody else, it is shown instead of the apps.
    importing: Option<Importing>,
    /// The person chooses how the selected app goes to somebody else.
    sharing: Option<Sharing>,
    /// The person puts the selected app into Agora.
    publishing: Option<Publish>,
    agora: Agora,
    connections: Connections,
    skills: Skills,
    /// The new version that the person looks at.
    update: Option<Updating>,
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
            "shelf",
            "find",
            "pick",
            "open",
            "tags",
            "allow",
            "ask_again",
            "pin",
            "share",
            "remove",
            "look",
            "update",
            "skip",
            "show",
            "save",
            "import",
            "look_at_file",
            "file",
            "back",
            "get",
            "try",
            "code",
            "source",
            "publish",
            "review",
            "connection",
            "pick_skill",
            "skill_on",
            "remove_skill",
            "export_skill",
            "skill_file",
            "add_skill",
            "skill_folder",
        ];
        self.hooks.messages(&names, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let commands = self.handle(&msg);
        self.mark_connections();
        commands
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

    /// `FsRead` and `Web` are for the apps that can be imported, and the agent helps to publish one.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop, Capability::FsRead, Capability::Web, Capability::AskAgent]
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
        if system.skills.len() > self.system.skills.len() {
            // Undo has brought one back.
            self.model.news.clear();
        }
        self.system = system.clone();
        self.learn_times();
        self.observe_connections();
    }
}

impl Drawer {
    fn handle(&mut self, msg: &Message) -> Vec<Command> {
        let index = msg.index("index");
        let is_answer = is_answer(&msg.msg_type);
        if !is_answer {
            self.model.news.clear();
        }
        if let Some(commands) = self.use_connections(msg) {
            return commands;
        }
        if let Some(commands) = self.use_market(msg).or_else(|| self.use_skills(msg)) {
            return commands;
        }
        match msg.msg_type.as_str() {
            "shelf" => {
                self.model.new_tags = None;
                self.model.close_pages();
                self.model.shelf = index.and_then(|index| self.shelves().into_iter().nth(index));
                self.model.selected = None;
                if self.shelf() == Shelf::Agora {
                    return self.model.agora.open();
                }
                if self.shelf() == Shelf::Connections {
                    return self.open_connections();
                }
                if self.shelf() == Shelf::Skills {
                    return self.open_skills();
                }
                if self.shelf() == Shelf::Updates {
                    let mut commands = vec![send("os.look_for_updates", json!({}))];
                    commands.extend(self.read_update());
                    return commands;
                }
            }
            "news" => return self.found_updates(msg),
            "look" => return self.read_update(),
            "update_read" => self.take_update(msg),
            "effect_failed" if self.is_reading_update() => self.model.update = None,
            "update" | "skip" => return self.end_update(msg.msg_type == "update"),
            "find" => {
                let words = msg.text("value").unwrap_or_default();
                self.model.words = words.into();
                if msg.payload.get("submit").is_none() {
                    // What is found is on the shelves.
                    self.model.close_pages();
                } else if is_place(words) && msg.actor.is_owner() {
                    let folder = std::mem::take(&mut self.model.words);
                    return self.model.look_at_folder(folder.trim());
                } else if !is_address(words) {
                    return self.open();
                } else if msg.actor.is_owner() {
                    let address = std::mem::take(&mut self.model.words);
                    return self.model.look_at(address.trim());
                }
            }
            "pick" => {
                let item = index.and_then(|index| self.shown().into_iter().nth(index));
                (self.model.selected, self.model.new_tags) = (item.map(|it| it.id()), None);
                if msg.payload.get("open").is_some() {
                    return self.open();
                }
                return self.read_update();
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
                let id = self.selected().map(|item| item.id());
                self.model.new_tags = id.map(|id| (id, tags));
            }
            "pin" => {
                let Some(Item::App(app)) = self.selected() else { return Vec::new() };
                let pin = send("os.pin", json!({ "arg": format!("os.open:{}", app.info.id) }));
                self.model.news = tr("It is on the desktop now").into();
                return vec![pin];
            }
            "share" => self.model.sharing = Some(Sharing::default()),
            "back" if self.model.sharing.is_some() => self.model.sharing = None,
            "with_data" | "export" | "export_folder" | "whom" | "send_app" => {
                return self.share(msg);
            }
            "allow" => {
                let is_allowed = msg.payload["checked"] == true;
                let index = msg.text("arg").and_then(|it| it.parse().ok());
                return index.map(|index| self.allow(index, is_allowed)).unwrap_or_default();
            }
            "review" => return self.review(msg),
            "stop_review" => {
                let run = msg.text("arg").unwrap_or_default();
                return vec![send("os.cancel", json!({ "id": run }))];
            }
            "ask_again" => return self.ask_again(msg.text("arg").unwrap_or_default()),
            "remove" => return self.about_app("os.remove_app", json!({})),
            "file_written" => {
                let path = msg.text("path").unwrap_or_default();
                self.model.news = tr_with("Written to {path}", &[("path", &path)]);
            }
            _ => return self.model.import(msg),
        }
        Vec::new()
    }

    /// Opens the selected app, or shows its window. On the page of an app that the person has, it is that one.
    fn open(&self) -> Vec<Command> {
        if let Some(app) = self.replaced() {
            return vec![send("os.open", json!({ "app": app.info.id, "reuse": true }))];
        }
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

impl Model {
    fn close_pages(&mut self) {
        (self.importing, self.sharing, self.publishing) = (None, None, None);
    }
}

/// Whether somebody wrote where an app is, and not the name of one.
fn is_address(words: &str) -> bool {
    let words = words.trim();
    Address::read(words).is_some()
        || words.contains("://")
        || words.contains('.') && words.contains('/')
}

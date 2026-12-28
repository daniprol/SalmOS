//! The shelf Connections: services and programs that the person's agent and apps can use, see `services`.
//!
//! - `shelf`: what the person has, what they could have, and what the public list has.
//! - `adding`: the page for what they paste, and the pages of servers that are not added yet.
//! - `page`: the page of one connection. `values` are its fields for keys, `tools` what it can do.
//! - `stage`: how one is now, and what it needs.
//!
//! Only the person moves here: otherwise somebody else could change the page just before a click.

mod adding;
mod page;
mod shelf;
mod stage;
mod tools;
mod values;

use os_core::{Command, FoundServer, Message, ServiceInfo, Source, UiNode, tr, tr_with};
use serde::Serialize;
use serde_json::{Value, json};

use super::Drawer;
use super::choosing::Shelf;
use crate::apps::widgets::{browse, change_setting, forget_secret, send};
use crate::services::well_known;
use tools::May;

/// Opens the page of a connection. The agent box sends this too. Its `arg` is the id of a service, or of a
/// well-known server.
pub const OPEN: &str = "connection";
/// The same for one from the public list, by its place there.
const FOUND: &str = "found";
/// Copies the address of the page where the person signs in now.
const COPY_ADDRESS: &str = "copy_address";
/// Opens the page where the person makes a key for the service.
const KEY_PAGE: &str = "key_page";
/// The public list, for the mark on what comes from there.
const PUBLIC_LIST: &str = "registry.modelcontextprotocol.io";
/// Nobody looks for more than this. It is something that belongs into the field for adding.
const MAX_WORDS: usize = 60;

#[derive(Default, Serialize)]
pub struct Connections {
    page: Page,
    /// The id of the tool that the person looks at.
    tool: Option<String>,
    /// They enter another key in the place of the one that is there.
    changes_values: bool,
    /// Why nothing was added.
    problem: String,
    /// The last one that the person took away, and whether it is gone by now. Undo can bring it back.
    #[serde(skip)]
    removed: Option<(String, bool)>,
    /// The last result of adding that this window knows, see [`os_core::Adding::number`].
    #[serde(skip)]
    seen: Option<u64>,
    /// For the agent: what a server says about itself is not from the person.
    foreign: Vec<Source>,
}

#[derive(Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Page {
    #[default]
    All,
    Add,
    Found(usize),
    One(String),
}

impl Connections {
    fn go(&mut self, page: Page) {
        (self.page, self.tool, self.changes_values) = (page, None, false);
        self.problem.clear();
    }
}

impl Drawer {
    /// `None` when the message is about something else.
    pub fn use_connections(&mut self, msg: &Message) -> Option<Vec<Command>> {
        if msg.msg_type == OPEN && msg.actor.is_owner() {
            self.model.close_pages();
            (self.model.shelf, self.model.words) = (Some(Shelf::Connections), String::new());
            let id = msg.text("arg").map(String::from);
            self.model.connections.go(id.map_or(Page::All, Page::One));
            return Some(Vec::new());
        }
        if self.shelf() != Shelf::Connections || self.model.importing.is_some() {
            return None;
        }
        if msg.msg_type == "find" {
            return self.find_connections(msg);
        }
        if !msg.actor.is_owner() {
            return None;
        }
        let page = &mut self.model.connections;
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            "back" => page.go(Page::All),
            "add_own" => page.go(Page::Add),
            "mine" => {
                let id = index.and_then(|index| Some(self.mine().get(index)?.service.id.clone()));
                self.model.connections.go(id.map_or(Page::All, Page::One));
            }
            FOUND => {
                let index = msg.text("arg").and_then(|index| index.parse().ok());
                page.go(index.map_or(Page::All, Page::Found));
            }
            "connect" => return Some(self.connect()),
            "change_values" => page.changes_values = !page.changes_values,
            "remove_connection" => return Some(self.remove_connection()),
            COPY_ADDRESS => {
                let id = self.open_connection()?.service.id.clone();
                self.model.news = tr("Copied. Open it in a web browser on this computer").into();
                return Some(vec![send("os.copy_sign_in", json!({ "service": id }))]);
            }
            KEY_PAGE => {
                let page = self.open_connection().and_then(values::key_page);
                return Some(
                    page.map(|page| browse(&format!("https://{page}"))).into_iter().collect(),
                );
            }
            "remove_client" => {
                let name = self.open_connection().and_then(values::client_of).map(String::from);
                return Some(name.iter().map(|name| forget_secret(name)).collect());
            }
            "reads" | "changes" => {
                let is_first = msg.msg_type == "reads";
                self.model.connections.tool = self.open_connection().and_then(|info| {
                    let lists = self.lists(info);
                    let list = if is_first { lists.0 } else { lists.1 };
                    Some(list.get(index?)?.id.clone())
                });
            }
            "tool_may" => {
                let given = msg.text("arg").and_then(|index| index.parse().ok());
                return Some(self.let_tool(index.or(given)?));
            }
            "believe_all" => {
                let info = self.open_connection();
                let all = info.map(|info| self.claimed(info).into_iter().map(|it| (it, May::Run)));
                return Some(all.map(|all| self.decide(all)).unwrap_or_default());
            }
            _ => return None,
        }
        Some(Vec::new())
    }

    /// Reads again what is there, because the person can also add one with the `salmos` command.
    pub fn open_connections(&mut self) -> Vec<Command> {
        self.model.connections.go(Page::All);
        vec![send("os.find_servers", json!({ "words": "" }))]
    }

    /// The person types: that filters what is on the page. Enter asks the public list, but only for a few words.
    /// Whatever else somebody pastes could have a key in it.
    fn find_connections(&mut self, msg: &Message) -> Option<Vec<Command>> {
        self.model.words = msg.text("value").unwrap_or_default().into();
        if msg.payload.get("submit").is_none() {
            if !self.open_connection().is_some_and(tools::has_many) {
                self.model.connections.go(Page::All);
            }
            return Some(Vec::new());
        }
        let words = self.model.words.trim().to_string();
        if words.is_empty() || !msg.actor.is_owner() {
            return Some(Vec::new());
        }
        if is_server_address(&words) {
            self.model.words.clear();
            return Some(vec![send("os.add_server", json!({ "config": words }))]);
        }
        let is_plain = |it: char| it.is_alphanumeric() || " -_.'&+".contains(it);
        if words.chars().count() > MAX_WORDS || !words.chars().all(is_plain) {
            self.model.words.clear();
            self.model.connections.go(Page::Add);
            self.model.news = tr("Paste it here once more. This field shows stars").into();
            return Some(Vec::new());
        }
        self.model.connections.go(Page::All);
        Some(vec![send("os.find_servers", json!({ "words": words }))])
    }

    /// What came of adding, and which words in the window are not from the person.
    pub fn observe_connections(&mut self) {
        let adding = &self.system.adding;
        let page = &mut self.model.connections;
        let is_new = page.seen.is_some_and(|seen| adding.number > seen);
        page.seen = Some(adding.number);
        if is_new && self.model.shelf == Some(Shelf::Connections) {
            match adding.added.as_slice() {
                [] => page.problem = adding.problem.clone(),
                [one] => page.go(Page::One(one.clone())),
                several => {
                    page.go(Page::All);
                    let count = [("count", &several.len() as &dyn std::fmt::Display)];
                    self.model.news =
                        tr_with("{count} connections added. Each one waits for you", &count);
                }
            }
        }
        if let Some((id, is_gone)) = &mut self.model.connections.removed {
            let mut mine = self.system.services.iter().filter(|info| stage::is_mine(info));
            if !mine.any(|info| info.service.id == *id) {
                *is_gone = true;
            } else if *is_gone {
                // It is back, so what the window said about it is not true any more.
                self.model.connections.removed = None;
                self.model.news.clear();
            }
        }
        self.mark_connections();
    }

    /// Called after every change of the page.
    pub fn mark_connections(&mut self) {
        let is_open = self.shelf() == Shelf::Connections;
        let shows_list = self.system.adding.words == self.model.words.trim()
            && !self.system.adding.words.is_empty();
        self.model.connections.foreign = match &self.model.connections.page {
            _ if !is_open => Vec::new(),
            Page::One(id) => {
                let service = self.system.services.iter().find(|info| info.service.id == *id);
                let service = service.map(|info| &info.service).filter(|it| it.added().is_some());
                service
                    .map(|it| Source::service(&it.name, &json!(it.tools).to_string()))
                    .into_iter()
                    .collect()
            }
            Page::All if !shows_list => Vec::new(),
            Page::Add => Vec::new(),
            Page::All | Page::Found(_) => vec![Source::Page { site: PUBLIC_LIST.into() }],
        };
    }

    /// The service whose page is open. `None` for a server that is not added yet.
    fn open_connection(&self) -> Option<&ServiceInfo> {
        let Page::One(id) = &self.model.connections.page else { return None };
        self.system.services.iter().find(|info| info.service.id == *id)
    }

    fn found_server(&self, index: usize) -> Option<&FoundServer> {
        self.system.adding.found.as_ref()?.get(index)
    }

    /// The person wants what is on the page. A program is only added by that, and starts after another click, when its
    /// whole command is there.
    fn connect(&self) -> Vec<Command> {
        let config = match &self.model.connections.page {
            Page::One(id) => well_known::named(id).map(well_known::WellKnown::config),
            Page::Found(index) => self.found_server(*index).map(|server| server.config.clone()),
            Page::All | Page::Add => None,
        };
        let add = |config| send("os.add_server", json!({ "config": config, "connect": true }));
        config.map(add).into_iter().collect()
    }

    fn remove_connection(&mut self) -> Vec<Command> {
        let Some(info) = self.open_connection() else { return Vec::new() };
        let id = info.service.id.clone();
        let (remove, news) = match info.service.added() {
            Some(_) => (
                send("os.remove_server", json!({ "service": &id })),
                tr("Removed. Undo brings it back, without its keys"),
            ),
            None => (
                forget_secret(&info.service.key_name()),
                tr("Removed. To use it again, connect it again"),
            ),
        };
        self.model.connections.go(Page::All);
        self.model.connections.removed = Some((id, false));
        self.model.news = news.into();
        vec![remove]
    }

    /// The person chose what the open tool may do.
    fn let_tool(&self, index: usize) -> Vec<Command> {
        let info = self.open_connection();
        let tool = info.and_then(|info| self.chosen_tool(info));
        let chosen = tool.and_then(|tool| Some((tool, *May::choices(tool).get(index)?)));
        self.decide(chosen)
    }

    fn decide<'a>(
        &self,
        tools: impl IntoIterator<Item = (&'a os_core::ServiceTool, May)>,
    ) -> Vec<Command> {
        let settings = &self.system.settings;
        let (mut on, mut read) = (settings.tools.clone(), settings.tools_that_read.clone());
        for (tool, may) in tools {
            on.insert(tool.id.clone(), may != May::Off);
            match &tool.said {
                Some(said) if may == May::Run => read.insert(tool.id.clone(), said.version.clone()),
                _ => read.remove(&tool.id),
            };
        }
        let change =
            |key: &str, old: Value, new: Value| (old != new).then(|| change_setting(key, new));
        let changes = [
            change("tools", json!(settings.tools), json!(on)),
            change("tools_that_read", json!(settings.tools_that_read), json!(read)),
        ];
        changes.into_iter().flatten().collect()
    }

    pub fn connections_view(&self) -> UiNode {
        match &self.model.connections.page {
            Page::All => self.all_connections(),
            Page::Add => self.adding_page(),
            Page::Found(index) => match self.found_server(*index) {
                Some(server) => adding::found_page(server),
                None => self.all_connections(),
            },
            Page::One(id) => match (self.open_connection(), well_known::named(id)) {
                (Some(info), _) => self.connection_page(info),
                (None, Some(server)) => adding::well_known_page(server),
                (None, None) => self.all_connections(),
            },
        }
    }

    pub fn about_connections(&self) -> String {
        match (&self.model.connections.page, self.open_connection()) {
            (Page::One(_), Some(info)) => self.connection_status(info),
            (Page::One(_) | Page::Found(_), _) => tr("It is not connected yet").into(),
            (Page::Add, _) => tr("Nothing is started before you say so").into(),
            (Page::All, _) => self.connections_status(),
        }
    }
}

/// Whether somebody wrote where a server is. With a password or a key in it, it belongs into the field with stars.
pub fn is_server_address(words: &str) -> bool {
    let words = words.trim();
    let is_url = words.starts_with("https://") || words.starts_with("http://");
    is_url && !words.contains(|it: char| it.is_whitespace() || "?@#".contains(it))
}

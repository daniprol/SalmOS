//! Talk: what the people in a workspace write to each other. Every workspace has one. It has nothing to do
//! with SalmIRC, and what is said stays on the computer that has the workspace.
//!
//! Like the other apps of the OS it is not in the history: undo must not take back what somebody said.

use os_core::{
    Actor, App, AppInfo, AppState, Capability, Command, IconName, Message, OsError, Space,
    SystemInfo, TextStyle, UiNode, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::{dim, row, send, send_to, spaced, text, window};
use super::{TALK_ID, patches_only};
use crate::lua::{LuaHooks, local_times};

/// The oldest lines go first.
const MAX_LINES: usize = 500;
/// Letters in one message.
const MAX_TEXT: usize = 4000;
/// What somebody did in a card: `card:<window>:<id>`.
const CARD: &str = "card";
/// The link below a card. The window opens at the computer of whoever clicks.
pub const OPEN_CARD: &str = "open_card";
/// How long the date is in `2026-12-27 14:03`.
const DATE: usize = 10;
/// How long the year is in it, with the dash.
const YEAR: usize = 5;

#[derive(Default)]
pub struct Talk {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Model {
    /// The id of the workspace.
    space: String,
    lines: Vec<Line>,
    /// What the person here types. Guests have their own.
    draft: String,
    /// How many lines the person has seen.
    seen: usize,
}

#[derive(Serialize, Deserialize)]
struct Line {
    who: String,
    /// Local time, such as `2026-12-27 14:03`. Empty for a moment, until the app sees the clock.
    at: String,
    text: String,
    /// The window of an app whose card is here. Then `text` is its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    card: Option<String>,
}

impl App for Talk {
    fn id(&self) -> &str {
        TALK_ID
    }

    fn title(&self) -> &str {
        tr("Talk")
    }

    fn icon(&self) -> IconName {
        IconName::Chat
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["say", "draft"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let is_guest = matches!(msg.actor, Actor::Remote(_));
        let words = msg.text("value").or(msg.text("text")).unwrap_or_default();
        match msg.msg_type.as_str() {
            "in" if !is_guest => {
                self.model.space = msg.text("space").unwrap_or_default().into();
            }
            // `say` is for agents.
            "draft" if msg.payload["submit"] == true => {
                if !is_guest {
                    self.model.draft.clear();
                }
                self.say(&msg.actor, words);
            }
            "say" => self.say(&msg.actor, words),
            // The menu with the apps, see `crate::desktop` for what comes back.
            "put" => {
                let app = msg.index("index").and_then(|index| self.apps().into_iter().nth(index));
                let put = |app: AppInfo| send("os.put_card", json!({ "app": app.id }));
                return app.map(put).into_iter().collect();
            }
            "show_card" => self.show_card(&msg),
            CARD => return self.to_card(&msg).into_iter().collect(),
            OPEN_CARD if !is_guest => {
                let window = msg.text("arg").filter(|window| self.has_card(window));
                return window.map(|id| send_to(id, "os.focus", json!({}))).into_iter().collect();
            }
            "draft" if !is_guest => self.model.draft = words.into(),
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

    /// Its cards send what people do to other windows.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Desktop]
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if state.model.get("lines").is_some() {
            self.model = serde_json::from_value(state.model.clone())?;
        }
        self.hooks.restore(&state.patches)
    }

    /// What others wrote since the person was in the workspace.
    fn news(&self) -> usize {
        self.model.lines.len().saturating_sub(self.model.seen)
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.system = system.clone();
        let is_new = |line: &&mut Line| line.at.is_empty();
        for line in self.model.lines.iter_mut().filter(is_new) {
            let now = local_times(&[system.work.now_ms]).unwrap_or_default();
            line.at = now.into_iter().next().unwrap_or_default();
            let window =
                system.windows.iter().find(|window| Some(&window.id) == line.card.as_ref());
            if let Some(window) = window {
                line.text = window.title.clone();
            }
        }
        if system.space.as_ref() == Some(&self.model.space) {
            self.model.seen = self.model.lines.len();
        }
    }
}

impl Talk {
    fn say(&mut self, actor: &Actor, words: &str) {
        let words = words.trim();
        if words.is_empty() {
            return;
        }
        self.add(actor, words.chars().take(MAX_TEXT).collect(), None);
    }

    fn add(&mut self, actor: &Actor, text: String, card: Option<String>) {
        let me = &self.system.person;
        let who = match actor {
            Actor::Remote(name) => name.clone(),
            Actor::Agent(_) => tr_with("{name}'s agent", &[("name", me)]),
            Actor::Human | Actor::Device(_) | Actor::System => me.clone(),
        };
        self.model.lines.push(Line { who, at: String::new(), text, card });
        let too_many = self.model.lines.len().saturating_sub(MAX_LINES);
        self.model.lines.drain(..too_many);
        self.model.seen = self.model.seen.saturating_sub(too_many);
    }

    /// The apps that have a card, in the order of the menu.
    fn apps(&self) -> Vec<AppInfo> {
        let saved = self.system.saved_apps.iter().map(|app| &app.info);
        let all = self.system.apps.iter().chain(saved);
        all.filter(|app| app.has_card).cloned().collect()
    }

    fn space(&self) -> Option<&Space> {
        self.system.spaces.iter().find(|space| space.id == self.model.space)
    }

    /// Whether the card of a window is in this talk. The window must be in the same workspace.
    fn has_card(&self, window: &str) -> bool {
        self.model.lines.iter().any(|line| line.card.as_deref() == Some(window))
            && self.space().is_some_and(|space| space.windows.iter().any(|id| id == window))
    }

    /// The OS has opened a window for it.
    fn show_card(&mut self, msg: &Message) {
        let Some(window) = msg.text("window").filter(|window| !self.has_card(window)) else {
            return;
        };
        // The title comes with the next look at the desktop.
        self.add(&msg.actor, String::new(), Some(window.into()));
    }

    /// Somebody used a widget in a card. Its app hears it as if they had used its window.
    fn to_card(&self, msg: &Message) -> Option<Command> {
        let (window, id) = msg.text("arg")?.split_once(':')?;
        if !self.has_card(window) || id.starts_with("os.") {
            return None;
        }
        let mut payload = msg.payload.clone();
        let fields = payload.as_object_mut()?;
        fields.remove("arg");
        let msg_type = id.split_once(':').map_or(id, |(msg_type, arg)| {
            fields.insert("arg".into(), arg.into());
            msg_type
        });
        Some(send_to(window, msg_type, payload))
    }

    fn default_view(&self) -> UiNode {
        let space = self.space();
        let name = space.map_or("", |space| space.name.as_str());
        let others = space.into_iter().flat_map(|space| space.people.keys().map(String::as_str));
        let people: Vec<&str> = [self.system.person.as_str()].into_iter().chain(others).collect();
        let mut head = vec![text(name, TextStyle::Strong), dim(people.join(", "))];
        let apps = self.apps();
        if !apps.is_empty() {
            head.push(UiNode::Menu {
                id: "put".into(),
                label: tr("Add an app").into(),
                items: apps.iter().map(|app| app.title.clone()).collect(),
                icons: apps.iter().map(|app| app.icon).collect(),
            });
        }
        let mut lines: Vec<UiNode> = self.model.lines.iter().map(|line| self.line(line)).collect();
        if lines.is_empty() {
            lines.push(dim(tr("Nobody has written anything yet.")));
        }
        let log = UiNode::Scroll { id: "log".into(), follow: true, children: lines };
        let mut write = UiNode::input("draft", &self.model.draft, tr("Write to everybody here"));
        if let UiNode::Input { own, .. } = &mut write {
            *own = true;
        }
        let mut window = window(self.title(), 440, 540, vec![row(head), log, write]);
        if let UiNode::Window { flush, .. } = &mut window {
            *flush = true;
        }
        window
    }

    fn line(&self, line: &Line) -> UiNode {
        let latest = self.model.lines.last().and_then(|line| line.at.get(..DATE));
        let is_today = line.at.get(..DATE) == latest;
        let from = if is_today { DATE + 1 } else { YEAR };
        let time = format!(" {}", line.at.get(from..).unwrap_or_default());
        let head = UiNode::Flow { children: vec![text(&line.who, TextStyle::Strong), dim(time)] };
        let content = match &line.card {
            None => text(&line.text, TextStyle::Normal),
            Some(window) => self.card(window, &line.text),
        };
        spaced(3, vec![head, content])
    }

    fn card(&self, window: &str, title: &str) -> UiNode {
        let card = self.system.cards.get(window).filter(|_| self.has_card(window));
        let children = match card {
            Some(card) => {
                let open = UiNode::Link {
                    id: format!("{OPEN_CARD}:{window}"),
                    label: tr("Open as a window").into(),
                    style: TextStyle::Dim,
                };
                vec![card.clone(), open]
            }
            None => vec![dim(tr("Its window is closed."))],
        };
        UiNode::Group { label: title.into(), children }
    }
}

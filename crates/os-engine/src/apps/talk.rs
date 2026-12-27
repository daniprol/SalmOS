//! Talk: what the people in a workspace write to each other. Every workspace has one. It has nothing to do
//! with SalmIRC, and what is said stays on the computer that has the workspace.
//!
//! Like the other apps of the OS it is not in the history: undo must not take back what somebody said.

use os_core::{
    Actor, App, AppState, Command, IconName, Message, OsError, SystemInfo, TextStyle, UiNode, tr,
    tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::{dim, row, spaced, text, window};
use super::{TALK_ID, patches_only};
use crate::lua::{LuaHooks, local_times};

/// The oldest lines go first.
const MAX_LINES: usize = 500;
/// Letters in one message.
const MAX_TEXT: usize = 4000;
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
        let me = &self.system.person;
        let who = match actor {
            Actor::Remote(name) => name.clone(),
            Actor::Agent(_) => tr_with("{name}'s agent", &[("name", me)]),
            Actor::Human | Actor::Device(_) | Actor::System => me.clone(),
        };
        let text = words.chars().take(MAX_TEXT).collect();
        self.model.lines.push(Line { who, at: String::new(), text });
        let too_many = self.model.lines.len().saturating_sub(MAX_LINES);
        self.model.lines.drain(..too_many);
        self.model.seen = self.model.seen.saturating_sub(too_many);
    }

    fn default_view(&self) -> UiNode {
        let space = self.system.spaces.iter().find(|space| space.id == self.model.space);
        let name = space.map_or("", |space| space.name.as_str());
        let others = space.into_iter().flat_map(|space| space.people.keys().map(String::as_str));
        let people: Vec<&str> = [self.system.person.as_str()].into_iter().chain(others).collect();
        let head = row(vec![text(name, TextStyle::Strong), dim(people.join(", "))]);
        let mut lines: Vec<UiNode> = self.model.lines.iter().map(|line| self.line(line)).collect();
        if lines.is_empty() {
            lines.push(dim(tr("Nobody has written anything yet.")));
        }
        let log = UiNode::Scroll { id: "log".into(), follow: true, children: lines };
        let mut write = UiNode::input("draft", &self.model.draft, tr("Write to everybody here"));
        if let UiNode::Input { own, .. } = &mut write {
            *own = true;
        }
        let mut window = window(self.title(), 440, 540, vec![head, log, write]);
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
        spaced(3, vec![head, text(&line.text, TextStyle::Normal)])
    }
}

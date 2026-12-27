//! History: everything that happened, and a way back to any moment of it.
//!
//! It opens with the steps that can be undone, and shows what the selected one changed. A slider moves
//! the whole desktop through them. A button in the toolbar shows the event bus instead. The app only
//! knows what it is showing. The steps come from the OS through `observe`, and what one of them changed
//! comes as the answer to a command.

mod events;
mod moments;
mod view;

use std::collections::{BTreeMap, BTreeSet};

use os_core::{
    App, AppState, Capability, Command, DiffLine, IconName, Message, OsError, SystemInfo, UiNode,
    tr,
};
use serde::Serialize;
use serde_json::{Value, json};

pub use self::moments::{Moment, ago, current, moments};
use super::widgets::send;
use super::{HISTORY_ID, patches_only};
use crate::history::TOOK_BACK;
use crate::lua::{LuaHooks, local_times};

const CHANGES: usize = 0;
const EVENTS: usize = 1;
/// What the times start with.
const DATE: &str = "2026-12-25";
const MESSAGES: [&str; 13] = [
    "tab",
    "travel",
    "at",
    "now",
    "show",
    "event",
    "undo",
    "redo",
    "search",
    "find",
    "by_agent",
    "history_changed",
    "changes_read",
];

#[derive(Default)]
pub struct History {
    model: Model,
    system: SystemInfo,
    /// What some steps changed. Not in the model, because it can be long and the OS has it anyway.
    comparison: Comparison,
    /// The local time of each moment, as `2026-12-25 19:30`.
    times: BTreeMap<u64, String>,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    tab: usize,
    /// The `seq` of the event whose details are showing.
    event: Option<u64>,
    /// Only the steps with these words are showing. `None` when the person doesn't search.
    words: Option<String>,
    /// Only the steps of the agent are showing.
    by_agent: bool,
    /// The part of the history to look at without going there, as positions before and after it.
    /// Without one, that is the step that the desktop is at.
    shown: Option<(usize, usize)>,
    /// Of `shown`, only what this run of an agent changed.
    run: Option<String>,
}

#[derive(Default)]
struct Comparison {
    part: (usize, usize),
    lines: Vec<DiffLine>,
}

impl App for History {
    fn id(&self) -> &str {
        HISTORY_ID
    }

    fn title(&self) -> &str {
        tr("History")
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&MESSAGES, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        self.handle(&msg).into_iter().collect()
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
        self.learn_times();
    }
}

impl History {
    fn handle(&mut self, msg: &Message) -> Option<Command> {
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            // The button in the toolbar has no index. It goes to the other page.
            "tab" => {
                let other = if self.model.tab == EVENTS { CHANGES } else { EVENTS };
                self.model.tab = index.unwrap_or(other);
            }
            "search" => {
                let is_closed = self.model.words.is_none();
                self.model.words = is_closed.then(String::new);
                self.model.tab = CHANGES;
            }
            "find" => {
                self.model.tab = CHANGES;
                self.model.words = msg.text("value").map(String::from);
            }
            "by_agent" => {
                self.model.by_agent = !self.model.by_agent;
                self.model.tab = CHANGES;
            }
            "event" => {
                let event = index.and_then(|index| self.system.events.iter().rev().nth(index));
                self.model.event = event.map(|event| event.seq);
            }
            "undo" => return self.go(send("os.undo", json!({}))),
            "redo" => return self.go(send("os.redo", json!({}))),
            "now" => return self.go(travel(self.system.changes.len())),
            "travel" => {
                let moments = moments(&self.system);
                let mut shown = moments.iter().rev().filter(|moment| self.shows(moment));
                let position = shown.nth(index?)?.position;
                return self.go(travel(position));
            }
            "at" => {
                let index = msg.payload.get("value")?.as_f64()? as usize;
                let position = moments(&self.system).get(index)?.position;
                return self.go(travel(position));
            }
            "show" => {
                let (from, to) = (msg.index("from")?, msg.index("to")?);
                let run = msg.text("run").map(String::from);
                self.model = Model { shown: Some((from, to)), run, ..Model::default() };
                return self.read();
            }
            "history_changed" => {
                self.model.shown.take_if(|(_, to)| *to > self.system.changes.len());
                return self.read();
            }
            "changes_read" => {
                let part = (msg.index("from")?, msg.index("to")?);
                let lines = serde_json::from_value(msg.payload.get("lines")?.clone()).ok()?;
                self.comparison = Comparison { part, lines };
            }
            _ => {}
        }
        None
    }

    /// Moves the desktop, and then looks at the step where it is.
    fn go(&mut self, command: Command) -> Option<Command> {
        self.model.shown = None;
        Some(command)
    }

    /// Asks what the selected step changed. The answer is `changes_read`.
    fn read(&self) -> Option<Command> {
        let (from, to) = self.selected_part()?;
        let run = self.model.run.clone().filter(|_| self.model.shown.is_some());
        Some(Command::ReadChanges { from, to, run })
    }

    /// The step that the desktop is at, or what somebody wants to see. `None` at the beginning.
    fn selected_part(&self) -> Option<(usize, usize)> {
        if self.model.shown.is_some() {
            return self.model.shown;
        }
        let moments = moments(&self.system);
        let now = current(&moments, &self.system);
        Some((moments.get(now.checked_sub(1)?)?.position, moments[now].position))
    }

    /// Whether a step is one of those that the person wants to see.
    fn shows(&self, moment: &Moment) -> bool {
        let label = moment.label.to_lowercase();
        let words = self.model.words.as_deref().unwrap_or_default().to_lowercase();
        words.split_whitespace().all(|word| label.contains(word))
            && (moment.is_by_agent() || !self.model.by_agent)
    }

    /// The icon of the app that a step or a window id starts with, as in `Notes: save` and
    /// `notes-2`.
    fn icon_of(&self, text: &str) -> IconName {
        let text = text.strip_prefix(tr(TOOK_BACK)).unwrap_or(text);
        let starts_with = |name: &str| {
            text.strip_prefix(name)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '-']))
        };
        let mut apps = self.system.apps.iter();
        let app = apps.find(|app| starts_with(&app.title) || starts_with(&app.id));
        app.map_or(IconName::Computer, |app| app.icon)
    }

    /// Such as `18:42`, or `12-24 18:42` when it was not today.
    fn time(&self, at_ms: u64) -> String {
        let time_of = |at_ms: &u64| self.times.get(at_ms).map_or("", String::as_str);
        let latest = self.system.events.last().map_or("", |event| time_of(&event.at_ms));
        let time = time_of(&at_ms);
        let is_today = time.get(..DATE.len()) == latest.get(..DATE.len());
        time.get(if is_today { DATE.len() + 1 } else { "2026-".len() }..).unwrap_or_default().into()
    }

    /// Works out the local time of whatever is new. Only that, because it takes a moment and this
    /// happens after each key.
    fn learn_times(&mut self) {
        let changes = self.system.changes.iter().map(|change| change.at_ms);
        let needed: BTreeSet<u64> =
            changes.chain(self.system.events.iter().map(|event| event.at_ms)).collect();
        self.times.retain(|at_ms, _| needed.contains(at_ms));
        let new: Vec<u64> =
            needed.into_iter().filter(|at_ms| !self.times.contains_key(at_ms)).collect();
        if !new.is_empty() {
            self.times.extend(new.iter().copied().zip(local_times(&new).unwrap_or_default()));
        }
    }
}

fn travel(position: usize) -> Command {
    send("os.travel", json!({ "position": position }))
}

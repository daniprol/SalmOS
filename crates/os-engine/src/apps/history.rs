//! History: everything that happened, and a way back to any moment of it.
//!
//! It opens with the changes that can be undone. A button in the toolbar shows the event bus
//! instead. Each line has the time and who did it. The app only knows what it is showing. All the
//! rest comes from the OS through `observe`.

use std::collections::{BTreeMap, BTreeSet};

use os_core::{
    Actor, App, AppState, Capability, Command, EventRecord, IconName, Message, OsError, SystemInfo,
    TextAlign, TextStyle, UiNode,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{dim, input, page, row, send, shorten};
use super::{HISTORY_ID, patches_only};
use crate::lua::{LuaHooks, local_times};

const CHANGES: usize = 0;
const EVENTS: usize = 1;
const YOU: &str = "You";
/// What the times start with.
const DATE: &str = "2026-12-25";

#[derive(Default)]
pub struct History {
    model: Model,
    system: SystemInfo,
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
}

impl App for History {
    fn id(&self) -> &str {
        HISTORY_ID
    }

    fn title(&self) -> &str {
        "History"
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks
            .messages(&["tab", "travel", "event", "undo", "redo", "search", "find"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            // The button in the toolbar has no index. It goes to the other page.
            "tab" => {
                let other = if self.model.tab == EVENTS { CHANGES } else { EVENTS };
                self.model.tab = index.unwrap_or(other);
            }
            "search" => {
                self.model.tab = CHANGES;
                self.model.words =
                    if self.model.words.is_none() { Some(String::new()) } else { None };
            }
            "find" => {
                self.model.tab = CHANGES;
                self.model.words = msg.text("value").map(String::from);
            }
            "undo" => return vec![send("os.undo", json!({}))],
            "redo" => return vec![send("os.redo", json!({}))],
            "event" => {
                let event = index.and_then(|index| self.system.events.iter().rev().nth(index));
                self.model.event = event.map(|event| event.seq);
            }
            "travel" => {
                let moments = moments(&self.system);
                let mut shown = moments.iter().rev().filter(|moment| self.shows(moment));
                let moment = index.and_then(|index| shown.nth(index));
                let travel =
                    |moment: &Moment| send("os.travel", json!({ "position": moment.position }));
                return moment.map(travel).into_iter().collect();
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
        self.learn_times();
    }
}

impl History {
    fn default_view(&self) -> UiNode {
        let content = if self.model.tab == EVENTS { self.events() } else { self.changes() };
        page("History", 560, 380, [vec![self.toolbar()], content].concat())
    }

    fn toolbar(&self) -> UiNode {
        if let Some(words) = &self.model.words {
            return row(vec![
                input("find", words, "What happened"),
                UiNode::icon_button("search", IconName::Close, "Close the search", true),
            ]);
        }
        let SystemInfo { changes, events, position, .. } = &self.system;
        let shows_events = self.model.tab == EVENTS;
        let count = match (shows_events, moments(&self.system).len() - 1) {
            (true, _) => format!("The last {} events", events.len()),
            (false, 1) => "1 step".into(),
            (false, steps) => format!("{steps} steps"),
        };
        let count = UiNode::Text { content: count, style: TextStyle::Dim, align: TextAlign::Right };
        let mut switch =
            UiNode::icon_button("tab", IconName::Menu, "Every event, for the curious", true);
        if let UiNode::Button { active, .. } = &mut switch {
            *active = shows_events;
        }
        let children = vec![
            UiNode::icon_button("undo", IconName::Undo, "Undo", *position > 0),
            UiNode::icon_button("redo", IconName::Redo, "Redo", *position < changes.len()),
            count,
            UiNode::icon_button("search", IconName::Search, "Search in the history", true),
            switch,
        ];
        UiNode::Row { gap: None, children }
    }

    /// Newest first. The selected one is where the desktop is now, those above it were undone.
    fn changes(&self) -> Vec<UiNode> {
        let moments = moments(&self.system);
        let now = current(&moments, &self.system);
        let shown = || moments.iter().enumerate().rev().filter(|(_, moment)| self.shows(moment));
        let row = |(index, moment): (usize, &Moment)| {
            let undone = if index > now { " (undone)" } else { "" };
            let time = moment.at_ms.map_or(String::new(), |at_ms| self.time(at_ms));
            vec![time, moment.who.clone(), format!("{}{undone}", moment.label)]
        };
        let rows: Vec<_> = shown().map(row).collect();
        let icons = shown().map(|(_, moment)| self.icon_of(&moment.label)).collect();
        let selected = shown().position(|(index, _)| index == now);
        let hint = if rows.is_empty() {
            "Nothing found"
        } else {
            "Click a line to go back to that moment"
        };
        vec![table("travel", &["Time", "Who", "What"], rows, icons, selected), dim(hint)]
    }

    /// Whether a step has the words that the person searches for.
    fn shows(&self, moment: &Moment) -> bool {
        let label = moment.label.to_lowercase();
        let words = self.model.words.as_deref().unwrap_or_default().to_lowercase();
        words.split_whitespace().all(|word| label.contains(word))
    }

    fn events(&self) -> Vec<UiNode> {
        let newest_first = || self.system.events.iter().rev();
        let selected = newest_first().position(|event| Some(event.seq) == self.model.event);
        let details = match selected.and_then(|index| newest_first().nth(index)) {
            Some(event) => shorten(&payload_text(&event.message.payload, 200), 400),
            None => "Click a line to see all of it".into(),
        };
        let row = |event: &EventRecord| {
            let Message { actor, window_id, msg_type, payload } = &event.message;
            let details = shorten(&payload_text(payload, 30), 40);
            vec![self.time(event.at_ms), who(actor), window_id.clone(), msg_type.clone(), details]
        };
        let headers = ["Time", "Who", "Window", "Message", "Details"];
        let rows = newest_first().map(row).collect();
        let icons = newest_first().map(|event| self.icon_of(&event.message.window_id)).collect();
        vec![table("event", &headers, rows, icons, selected), dim(details)]
    }

    /// The icon of the app that a step or a window id starts with, as in `Notes: save` and
    /// `notes-2`.
    fn icon_of(&self, text: &str) -> IconName {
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

fn table(
    id: &str,
    headers: &[&str],
    rows: Vec<Vec<String>>,
    icons: Vec<IconName>,
    selected: Option<usize>,
) -> UiNode {
    UiNode::Table {
        id: id.into(),
        headers: headers.iter().map(|header| header.to_string()).collect(),
        rows,
        icons,
        selected_index: selected,
    }
}

/// How the person at this computer calls whoever did something.
fn who(actor: &Actor) -> String {
    match actor {
        Actor::Human => YOU.into(),
        Actor::Agent(_) => "Agent".into(),
        Actor::Remote(name) => name.clone(),
        Actor::System => "SalmOS".into(),
    }
}

/// A payload in one line, such as `path: a.txt, content: Dear Ana…`. Long texts are cut first,
/// because a payload can hold a whole file.
fn payload_text(payload: &Value, max_text: usize) -> String {
    match payload {
        Value::Object(fields) => {
            let field = |(name, value)| format!("{name}: {}", payload_text(value, max_text));
            fields.iter().map(field).collect::<Vec<_>>().join(", ")
        }
        Value::Array(items) => format!("{} items", items.len()),
        Value::String(text) => shorten(&text.replace('\n', " "), max_text),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A place in the history to travel to.
#[derive(Debug, PartialEq)]
pub struct Moment {
    /// When the step ended, and who did it. The beginning has neither.
    at_ms: Option<u64>,
    who: String,
    /// How many changes are in effect at this moment.
    pub position: usize,
    /// The step that led here.
    pub label: String,
}

impl Moment {
    /// For a tooltip: the label, and who did it when it was somebody else.
    pub fn for_tip(&self, max: usize) -> String {
        let label = shorten(&self.label, max);
        if self.who == YOU { label } else { format!("{label} ({})", self.who) }
    }
}

/// The start and the end of every step, oldest first. One step can be several changes: `save`
/// changes the app and writes a file. Undo takes them back together, so they are one moment.
pub fn moments(system: &SystemInfo) -> Vec<Moment> {
    let mut moments = vec![Moment {
        at_ms: None,
        who: String::new(),
        position: 0,
        label: "The beginning".into(),
    }];
    let mut position = 0;
    for step in system.changes.chunk_by(|a, b| a.seq == b.seq) {
        position += step.len();
        let mut label = step[0].label.clone();
        for also in &step[1..] {
            let mut letters = also.label.chars();
            let first = letters.next().map(|letter| letter.to_ascii_lowercase());
            label.extend([", "]);
            label.extend(first.into_iter().chain(letters));
        }
        let (at_ms, who) = (step.iter().map(|change| change.at_ms).max(), who(&step[0].actor));
        moments.push(Moment { at_ms, who, position, label });
    }
    moments
}

/// The index of the moment that the desktop is in.
pub fn current(moments: &[Moment], system: &SystemInfo) -> usize {
    moments.iter().rposition(|moment| moment.position <= system.position).unwrap_or(0)
}

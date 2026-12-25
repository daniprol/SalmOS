//! History: everything that happened, and a way back to any moment of it.
//!
//! The first tab shows the changes that can be undone, the second one the event bus. The app
//! only knows what it is showing. All the rest comes from the OS through `observe`.

use os_core::{
    App, AppState, Capability, Command, EventRecord, Message, OsError, SystemInfo, UiNode,
};
use serde::Serialize;
use serde_json::{Value, json};

use super::widgets::{button, dim, row, send, shorten, tabs, window};
use super::{HISTORY_ID, patches_only};
use crate::lua::LuaHooks;

const CHANGES: usize = 0;
const EVENTS: usize = 1;

#[derive(Default)]
pub struct History {
    model: Model,
    system: SystemInfo,
    hooks: LuaHooks,
}

#[derive(Default, Serialize)]
struct Model {
    tab: usize,
    /// The `seq` of the event whose details are showing.
    event: Option<u64>,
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
        ["tab", "travel", "undo", "redo", "event"].map(String::from).to_vec()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let index = msg.index("index");
        match msg.msg_type.as_str() {
            "tab" => self.model.tab = index.unwrap_or(CHANGES),
            "event" => {
                let event = index.and_then(|index| self.system.events.iter().rev().nth(index));
                self.model.event = event.map(|event| event.seq);
            }
            "travel" => {
                let moments = moments(&self.system);
                let moment = index.and_then(|index| moments.iter().rev().nth(index));
                let travel =
                    |moment: &Moment| send("os.travel", json!({ "position": moment.position }));
                return moment.map(travel).into_iter().collect();
            }
            "undo" => return vec![send("os.undo", json!({}))],
            "redo" => return vec![send("os.redo", json!({}))],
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
    }
}

impl History {
    fn default_view(&self) -> UiNode {
        let page = if self.model.tab == EVENTS { self.events() } else { self.changes() };
        window("History", 380, 260, vec![tabs(&["Changes", "Events"], self.model.tab, page)])
    }

    /// Newest first. The selected one is where the desktop is now, those above it were undone.
    fn changes(&self) -> Vec<UiNode> {
        let moments = moments(&self.system);
        let now = current(&moments, &self.system);
        let labels = moments.iter().enumerate().rev().map(|(index, moment)| {
            if index > now { format!("{} (undone)", moment.label) } else { moment.label.clone() }
        });
        vec![
            row(vec![
                button("undo", "Undo", self.system.position > 0),
                button("redo", "Redo", self.system.position < self.system.changes.len()),
                dim("Choose a moment to go there."),
            ]),
            UiNode::List {
                id: "travel".into(),
                items: labels.collect(),
                selected_index: Some(moments.len() - 1 - now),
            },
        ]
    }

    fn events(&self) -> Vec<UiNode> {
        let newest_first = || self.system.events.iter().rev();
        let selected = newest_first().position(|event| Some(event.seq) == self.model.event);
        let details = match selected.and_then(|index| newest_first().nth(index)) {
            Some(event) => shorten(&payload_text(&event.message.payload, 200), 400),
            None => "Choose an event to see all of it.".into(),
        };
        vec![
            UiNode::Table {
                icons: Vec::new(),
                id: "event".into(),
                headers: ["#", "Who", "Window", "Message", "Details"].map(String::from).to_vec(),
                rows: newest_first().map(event_row).collect(),
                selected_index: selected,
            },
            dim(details),
        ]
    }
}

fn event_row(event: &EventRecord) -> Vec<String> {
    let message = &event.message;
    vec![
        event.seq.to_string(),
        message.actor.to_string(),
        message.window_id.clone(),
        message.msg_type.clone(),
        shorten(&payload_text(&message.payload, 16), 24),
    ]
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
    /// How many changes are in effect at this moment.
    pub position: usize,
    /// The step that led here.
    pub label: String,
}

/// The start and the end of every step, oldest first. One step can be several changes: `save`
/// changes the app and writes a file. Undo takes them back together, so they are one moment.
pub fn moments(system: &SystemInfo) -> Vec<Moment> {
    let mut moments = vec![Moment { position: 0, label: "The beginning".into() }];
    let mut position = 0;
    for step in system.changes.chunk_by(|a, b| a.0 == b.0) {
        position += step.len();
        let mut label = step[0].1.clone();
        for (_, also) in &step[1..] {
            let mut letters = also.chars();
            let first = letters.next().map(|letter| letter.to_ascii_lowercase());
            label.extend([", "]);
            label.extend(first.into_iter().chain(letters));
        }
        moments.push(Moment { position, label });
    }
    moments
}

/// The index of the moment that the desktop is in.
pub fn current(moments: &[Moment], system: &SystemInfo) -> usize {
    moments.iter().rposition(|moment| moment.position <= system.position).unwrap_or(0)
}

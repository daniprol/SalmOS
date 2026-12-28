//! Describes windows to a model in as few words as possible: without defaults, without the
//! parts that the OS adds, and without endless lists and texts.

use os_core::{App, MessageFields, OsError, Outcome, UiNode, WindowInfo};
use serde_json::{Map, Value, json};

use super::cut;
use crate::builds::build_of;
use crate::desktop::DESKTOP_ID;
use crate::people::answer_of;
use crate::reviews::review_of;
use crate::runtime::Runtime;

/// How much of something is shown.
#[derive(Clone, Copy)]
struct Limits {
    text: usize,
    items: usize,
}

const STATE: Limits = Limits { text: 8_000, items: 200 };
/// For what the agent has seen or can look up. The widgets show the same texts as the state.
const BRIEF: Limits = Limits { text: 300, items: 60 };
/// How much of a terminal is in the widgets. The state has the rest.
const TERMINAL_LINES: usize = 10;
/// Files and the output of commands.
const OUTPUT: Limits = Limits { text: 20_000, items: 500 };

/// What the agent can do with the whole desktop. `os.permit` and others are for people.
const DESKTOP_MESSAGES: [&str; 15] = [
    "os.open",
    "os.view",
    "os.close",
    "os.focus",
    "os.minimize",
    "os.zoom",
    "os.snap",
    "os.move",
    "os.resize",
    "os.theme",
    "os.schedule",
    "os.schedule_switch",
    "os.unschedule",
    "os.run_scheduled",
    "os.setting",
];

/// In the look at the whole desktop. Otherwise a web page that is only open would be a part of every
/// request.
const LEFT_OUT: &str = "It has something that is not from the person. To read it, use inspect_ui";

/// A window, or the whole desktop, as a model sees it.
#[derive(Default)]
pub(super) struct Look {
    pub state: Value,
    pub widgets: Value,
    pub messages: Vec<String>,
    pub fields: MessageFields,
}

impl Runtime {
    pub(super) fn look_at(&mut self, window_id: &str) -> Result<Look, OsError> {
        self.observe();
        if let Some(build) = build_of(window_id) {
            let (state, widgets) = self.look_at_build(build)?;
            return Ok(Look { state, widgets, ..Look::default() });
        }
        if let Some(talk) = answer_of(window_id) {
            let state = self.look_at_question(talk)?;
            return Ok(Look { state, widgets: json!([]), ..Look::default() });
        }
        if let Some(review) = review_of(window_id) {
            let state = self.look_at_review(review)?;
            return Ok(Look { state, widgets: json!([]), ..Look::default() });
        }
        if window_id == DESKTOP_ID {
            return Ok(Look {
                state: self.describe_desktop(),
                widgets: self
                    .windows
                    .iter()
                    .map(|window| match self.private_in(&window.id) {
                        Some(it) => json!({ "id": window.id, "left_out": private_note(it) }),
                        None if !self.foreign_in(&window.id).is_empty() => {
                            json!({ "id": window.id, "left_out": LEFT_OUT })
                        }
                        None => json!({ "id": window.id, "widgets": self.widgets_of(&window.id, &*window.app) }),
                    })
                    .collect(),
                messages: DESKTOP_MESSAGES.map(String::from).to_vec(),
                ..Look::default()
            });
        }
        let app = self.app(window_id).ok_or_else(|| OsError::UnknownWindow(window_id.into()))?;
        if let Some(private) = self.private_in(window_id) {
            return Ok(Look {
                state: json!({ "left_out": private_note(private) }),
                widgets: json!([]),
                messages: app.available_messages(),
                fields: app.message_fields(),
            });
        }
        Ok(Look {
            state: shorten(&app.state_json(), STATE),
            widgets: self.widgets_of(window_id, app),
            messages: app.available_messages(),
            fields: app.message_fields(),
        })
    }

    /// The answer to `inspect_ui`.
    pub(crate) fn inspect(&mut self, window_id: &str) -> Result<Value, OsError> {
        let look = self.look_at(window_id)?;
        let error = self.windows.get(window_id).and_then(|window| window.error.clone());
        let mut description = json!({
            "state": look.state,
            "widgets": look.widgets,
            "messages": look.messages,
        });
        if !look.fields.is_empty() {
            description["fields"] = brief(&json!(look.fields));
        }
        if let Some(error) = error {
            description["error"] = json!(error);
        }
        let code = self.agent_code(window_id);
        if !code.is_empty() {
            description["code"] = shorten(&json!(code), STATE);
        }
        Ok(description)
    }

    /// What agents wrote for a window: the app itself, if it is theirs, and then the patches. An
    /// agent that has to repair an app can't do it without this.
    pub(super) fn agent_code(&self, window_id: &str) -> Vec<String> {
        let source = self.windows.get(window_id).and_then(|window| window.source.clone());
        let patches = self.app(window_id).map(|app| app.snapshot().patches);
        source.into_iter().chain(patches.unwrap_or_default()).collect()
    }

    fn widgets_of(&self, window_id: &str, app: &dyn App) -> Value {
        let mut widgets = brief_widgets(&app.view_for_agent());
        self.describe_documents(window_id, &mut widgets);
        widgets
    }

    fn describe_desktop(&self) -> Value {
        let system = self.system_info();
        let windows = system.windows.iter().zip(self.windows.iter()).map(|(info, window)| {
            let WindowInfo { id, title, focused, minimized, .. } = info;
            // A website, or whoever wrote a file, can choose the title too.
            let is_foreign = !self.foreign_in(id).is_empty();
            let title = if is_foreign { &window.app_id } else { title };
            let mut description = json!({ "id": id, "title": title, "place": window.place.rect });
            if let Some(view) = &window.view_of {
                description["view_of"] = json!(view.window);
            }
            for (name, value) in [("focused", focused), ("minimized", minimized)] {
                if *value {
                    description[name] = json!(true);
                }
            }
            description
        });
        let mut scheduled = system.schedule.clone();
        for last in scheduled.iter_mut().filter_map(|task| task.last.as_mut()) {
            // The app Scheduled has it. An agent wrote it, after it read who knows what.
            last.reply = String::new();
            if let Outcome::Failed(problem) = &mut last.outcome {
                *problem = String::new();
            }
        }
        json!({
            "windows": windows.collect::<Vec<_>>(),
            "free_space": self.windows.area(),
            "apps": self.app_ids(),
            "theme": system.theme,
            "themes": system.themes.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            "scale": system.display.scale,
            "sizes": system.settings.sizes,
            "scheduled": scheduled,
            "shortcuts": self.describe_shortcuts(),
        })
    }
}

/// Instead of a window with something private.
pub(super) fn private_note(private: &str) -> String {
    format!(
        "this window shows something private: {private}. Only the person can see it. If you need a \
         file, read it with fs_ops, and they are asked"
    )
}

pub(crate) fn brief_widgets(view: &UiNode) -> Value {
    let tree = serde_json::to_value(view).unwrap_or_default();
    shorten(&without_defaults(tree), BRIEF)
}

/// Removes the fields that say nothing. Positions such as `selected_index` stay, also when they
/// are 0.
fn without_defaults(node: Value) -> Value {
    match node {
        Value::Array(nodes) => nodes.into_iter().map(without_defaults).collect(),
        Value::Object(mut fields) => {
            if fields.get("type").is_some_and(|name| name == "terminal")
                && let Some(Value::Array(lines)) = fields.get_mut("lines")
            {
                lines.drain(..lines.len().saturating_sub(TERMINAL_LINES));
            }
            let useful = fields.into_iter().filter(|(name, value)| !is_default(name, value));
            useful
                .map(|(name, value)| (name, without_defaults(value)))
                .collect::<Map<_, _>>()
                .into()
        }
        other => other,
    }
}

fn is_default(name: &str, value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => true,
        Value::String(text) => match name {
            "content" => text.is_empty(),
            "style" if text == "output" => true,
            "fit" if text == "none" => true,
            _ => ["", "normal", "left"].contains(&text.as_str()),
        },
        Value::Array(items) => items.is_empty() || ["pixels", "colors"].contains(&name),
        Value::Number(number) => match name {
            "x" | "y" => true,
            "w" | "h" => number.as_i64() == Some(0),
            "rows" => number.as_i64() == Some(1),
            _ => false,
        },
        _ => false,
    }
}

pub(super) fn shorten_output(output: &Value) -> Value {
    shorten(output, OUTPUT)
}

/// The start of every text and list, to see what it is about.
pub(crate) fn brief(value: &Value) -> Value {
    shorten(value, BRIEF)
}

/// The start of every text that is longer than `max` characters, and all the rest.
pub(crate) fn shorten_texts(value: &Value, max: usize) -> Value {
    shorten(value, Limits { text: max, ..OUTPUT })
}

/// Whether the end of a text is missing in the result of a tool.
pub(crate) fn is_cut(text: &str) -> bool {
    text.chars().count() > OUTPUT.text
}

fn shorten(value: &Value, limits: Limits) -> Value {
    match value {
        Value::String(text) => cut(text, limits.text).into(),
        Value::Array(items) => {
            let mut short: Vec<Value> =
                items.iter().take(limits.items).map(|item| shorten(item, limits)).collect();
            if let Some(more @ 1..) = items.len().checked_sub(limits.items) {
                short.push(format!("... ({more} more)").into());
            }
            short.into()
        }
        Value::Object(fields) => {
            let short = fields.iter().map(|(name, value)| (name.clone(), shorten(value, limits)));
            short.collect::<Map<_, _>>().into()
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_are_described_without_noise() {
        let view: os_core::UiNode = serde_json::from_value(json!({
            "type": "window", "title": "Notes", "w": 300, "h": 200, "children": [
                { "type": "input", "id": "body", "value": "x".repeat(400), "rows": 8 },
                { "type": "button", "id": "save", "label": "Save", "kind": "primary" },
                { "type": "text", "content": "normal" },
                { "type": "tabs", "id": "tab", "labels": ["A"], "selected_index": 0 },
                { "type": "bitmap_box", "w": 1, "h": 1, "pixels": [0] },
            ],
        }))
        .unwrap();
        let tree = without_defaults(serde_json::to_value(view).unwrap());
        let expected = json!({ "type": "window", "title": "Notes", "w": 300, "h": 200, "children": [
            { "type": "input", "id": "body", "value": "x".repeat(400), "rows": 8 },
            { "type": "button", "id": "save", "label": "Save", "kind": "primary" },
            { "type": "text", "content": "normal" },
            { "type": "tabs", "id": "tab", "labels": ["A"], "selected_index": 0 },
            { "type": "bitmap_box", "w": 1, "h": 1 },
        ]});
        assert_eq!(tree, expected);
        let body = shorten(&tree, BRIEF)["children"][0]["value"].clone();
        assert!(body.as_str().unwrap().ends_with("... (100 more characters)"));
    }

    #[test]
    fn a_terminal_is_described_by_its_end() {
        let lines: Vec<_> =
            (0..40).map(|n| json!({ "text": n.to_string(), "style": "output" })).collect();
        let tree = without_defaults(json!({ "type": "terminal", "id": "line", "lines": lines }));
        let kept = tree["lines"].as_array().unwrap();
        assert_eq!((kept.len(), &kept[9]), (TERMINAL_LINES, &json!({ "text": "39" })));
    }

    #[test]
    fn long_lists_say_how_much_is_missing() {
        let limits = Limits { text: 3, items: 2 };
        assert_eq!(
            shorten(&json!([1, "añoß", 3, 4]), limits),
            json!([1, "año... (1 more characters)", "... (2 more)"])
        );
        assert_eq!(shorten(&json!([1, 2]), limits), json!([1, 2]));
    }
}

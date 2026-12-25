//! The words in the history, such as `Notes: typed in body`. People look for their way back with
//! them, so they say what happened and where. A message of an app is called what the app calls
//! it, because nobody else knows what it means.

use os_core::{Actor, ChangeKind, Message};

/// How much of a text that somebody entered is shown.
const MAX_ENTERED: usize = 24;

/// What `message` did in the app with this title.
///
/// [`super::History`] compares these to find out whether somebody still types in the same place,
/// or the same timer ticks again. So whatever tells two such messages apart must be in here.
pub fn app_label(title: &str, message: &Message) -> String {
    let mut name = message.msg_type.replace('_', " ");
    if let Some(arg) = message.text("arg") {
        name = format!("{name} {arg}");
    }
    let value = message.text("value").map(str::trim);
    let what = match value {
        Some("") if message.payload.get("submit").is_some() => format!("entered {name}"),
        Some(value) if message.payload.get("submit").is_some() => {
            let line = value.replace('\n', " ");
            let start: String = line.chars().take(MAX_ENTERED).collect();
            format!("entered {start}{}", if start.len() < line.len() { "…" } else { "" })
        }
        Some(_) => format!("typed in {name}"),
        None if message.payload.get("checked").is_some() => format!("switched {name}"),
        None if message.payload.get("index").is_some() => format!("chose in {name}"),
        None => name,
    };
    format!("{title}: {what}{}", by(&message.actor))
}

pub fn patch_label(title: &str, actor: &Actor) -> String {
    match actor {
        Actor::Agent(_) => format!("{title}: changed by the agent"),
        _ => format!("{title}: new code{}", by(actor)),
    }
}

pub fn closed_label(title: &str, actor: &Actor) -> String {
    format!("Closed {title}{}", by(actor))
}

/// The label of a file that was written or deleted.
pub fn file_label(kind: &ChangeKind, actor: &Actor) -> String {
    let what = match kind {
        ChangeKind::FileWritten { path, before: None, .. } => format!("Created {path}"),
        ChangeKind::FileWritten { path, .. } => format!("Saved {path}"),
        ChangeKind::FileTrashed { path, .. } => format!("Deleted {path}"),
        ChangeKind::FileRenamed { path, new_path } => format!("Renamed {path} to {new_path}"),
        ChangeKind::App { .. } | ChangeKind::WindowClosed { .. } => "A change".into(),
    };
    format!("{what}{}", by(actor))
}

/// Names anybody but the person at this computer.
fn by(actor: &Actor) -> String {
    match actor {
        Actor::Human | Actor::System => String::new(),
        Actor::Agent(_) => " (the agent)".into(),
        Actor::Remote(name) => format!(" ({name})"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn labels_say_what_happened() {
        let label = |actor: Actor, msg_type: &str, payload: Value| {
            app_label("Todo", &Message::new(actor, "todo-2", msg_type, payload))
        };
        let human = |msg_type: &str, payload: Value| label(Actor::Human, msg_type, payload);
        assert_eq!(human("draft", json!({ "value": "mi" })), "Todo: typed in draft");
        let enter = json!({ "value": "milk\nand bread, and a lot more", "submit": true });
        assert_eq!(human("draft", enter), "Todo: entered milk and bread, and a lo…");
        let empty = json!({ "value": "", "submit": true });
        assert_eq!(human("draft", empty), "Todo: entered draft");
        let checked = json!({ "checked": true, "arg": "3" });
        assert_eq!(human("toggle", checked), "Todo: switched toggle 3");
        assert_eq!(human("sort", json!({ "index": 1 })), "Todo: chose in sort");
        assert_eq!(human("clear_done", json!({})), "Todo: clear done");
        let agent = Actor::Agent("salmos".into());
        assert_eq!(label(agent, "add", json!({})), "Todo: add (the agent)");
        assert_eq!(label(Actor::Remote("ana".into()), "add", json!({})), "Todo: add (ana)");
    }

    #[test]
    fn files_are_named_by_what_happened_to_them() {
        let written = |before: Option<&str>| ChangeKind::FileWritten {
            path: "a.txt".into(),
            before: before.map(String::from),
            after: "new".into(),
            made_folder: None,
        };
        assert_eq!(file_label(&written(None), &Actor::Human), "Created a.txt");
        assert_eq!(file_label(&written(Some("old")), &Actor::Human), "Saved a.txt");
    }
}

//! The words in the history, such as `Notes: typed in body`. People look for their way back with
//! them, so they say what happened and where. A message of an app is called what the app calls
//! it, because nobody else knows what it means.

use os_core::{ChangeKind, Message};

/// How much of a text that somebody entered is shown.
const MAX_ENTERED: usize = 24;

/// How the label of a change begins that takes back another one.
pub const TOOK_BACK: &str = "Took back: ";

/// What `message` did in the app with this title. Who did it is not in here.
///
/// [`super::History`] compares these to find out whether somebody still types in the same place,
/// or the same timer ticks again. So whatever else tells two such messages apart must be in here.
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
    format!("{title}: {what}")
}

pub fn patch_label(title: &str) -> String {
    format!("{title}: new code")
}

pub fn closed_label(title: &str) -> String {
    format!("Closed {title}")
}

pub fn took_back_label(label: &str) -> String {
    format!("{TOOK_BACK}{label}")
}

/// The label of a file that was written or deleted.
pub fn file_label(kind: &ChangeKind) -> String {
    match kind {
        ChangeKind::FileWritten { path, before: None, .. } => format!("Created {path}"),
        ChangeKind::FileWritten { path, .. } => format!("Saved {path}"),
        ChangeKind::FileTrashed { path, .. } => format!("Deleted {path}"),
        ChangeKind::FileRenamed { path, new_path } => format!("Renamed {path} to {new_path}"),
        ChangeKind::FilesChanged { files, missed, .. } => {
            let paths: Vec<&String> = files.iter().map(|file| &file.path).chain(missed).collect();
            let what = match paths[..] {
                [path] => path.clone(),
                _ => format!("{} files", paths.len()),
            };
            if paths.is_empty() {
                return "A command ran. There are no copies, so undo can't take it back".into();
            }
            match missed.len() {
                0 => format!("A command changed {what}"),
                _ => format!("A command changed {what}. Undo has no copy of {}", missed.join(", ")),
            }
        }
        ChangeKind::Reverted { change, .. } => took_back_label(&file_label(change)),
        _ => "A change".into(),
    }
}

#[cfg(test)]
mod tests {
    use os_core::Actor;
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn labels_say_what_happened() {
        let label = |msg_type: &str, payload: Value| {
            app_label("Todo", &Message::new(Actor::Human, "todo-2", msg_type, payload))
        };
        assert_eq!(label("draft", json!({ "value": "mi" })), "Todo: typed in draft");
        let enter = json!({ "value": "milk\nand bread, and a lot more", "submit": true });
        assert_eq!(label("draft", enter), "Todo: entered milk and bread, and a lo…");
        let empty = json!({ "value": "", "submit": true });
        assert_eq!(label("draft", empty), "Todo: entered draft");
        let checked = json!({ "checked": true, "arg": "3" });
        assert_eq!(label("toggle", checked), "Todo: switched toggle 3");
        assert_eq!(label("sort", json!({ "index": 1 })), "Todo: chose in sort");
        assert_eq!(label("clear_done", json!({})), "Todo: clear done");
    }

    #[test]
    fn files_are_named_by_what_happened_to_them() {
        let written = |before: Option<&str>| ChangeKind::FileWritten {
            path: "a.txt".into(),
            before: before.map(String::from),
            after: "new".into(),
            made_folder: None,
        };
        assert_eq!(file_label(&written(None)), "Created a.txt");
        assert_eq!(file_label(&written(Some("old"))), "Saved a.txt");
    }
}

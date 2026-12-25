//! What the name of a file says about it: its icon, and the app that opens it.

use os_core::IconName;
use serde_json::{Value, json};

use super::FILES_ID;

/// Endings of files that are safe to show as text.
const TEXT_ENDINGS: [&str; 24] = [
    "txt", "md", "csv", "tsv", "json", "jsonl", "lua", "rs", "py", "js", "ts", "sh", "c", "h",
    "html", "css", "xml", "svg", "toml", "yaml", "yml", "ini", "conf", "log",
];
const PICTURE_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

/// Decided by the name, because asking the OS to read a picture shows an error. A name without an
/// ending, such as `Makefile`, is usually text.
pub fn is_text(name: &str) -> bool {
    ending(name).is_none_or(|ending| TEXT_ENDINGS.contains(&ending.as_str()))
}

pub fn file_icon(name: &str, is_dir: bool) -> IconName {
    if is_dir {
        return IconName::Folder;
    }
    let is_picture = |ending: String| PICTURE_ENDINGS.contains(&ending.as_str());
    if ending(name).is_some_and(is_picture) { IconName::Picture } else { IconName::File }
}

/// The payload of the `os.open` that opens something in the workspace: a text in Notes, and the
/// rest in Files, a folder from the inside and a file selected.
pub fn opens_path(path: &str, is_dir: bool) -> Value {
    let name = path.rsplit('/').next().unwrap_or_default();
    let (app, msg_type) =
        if !is_dir && is_text(name) { ("notes", "open_file") } else { (FILES_ID, "show") };
    let message = json!({ "msg_type": msg_type, "payload": { "path": path, "is_dir": is_dir } });
    json!({ "app": app, "reuse": true, "message": message })
}

fn ending(name: &str) -> Option<String> {
    name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase())
}

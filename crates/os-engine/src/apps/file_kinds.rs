//! What the name of a file says about it: its icon, and the app that opens it.

use os_core::IconName;
use os_core::package::ENDING;
use os_core::skill::SKILL_FILE;
use serde_json::{Value, json};

use super::drawer::importing::SKILL_ENDING;
use super::{DRAWER_ID, FILES_ID, VIEWER_ID};
use crate::documents::has_colors;

/// Endings of files that are safe to show as text.
const TEXT_ENDINGS: [&str; 24] = [
    "txt", "md", "csv", "tsv", "json", "jsonl", "lua", "rs", "py", "js", "ts", "sh", "c", "h",
    "html", "css", "xml", "svg", "toml", "yaml", "yml", "ini", "conf", "log",
];
const PICTURE_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
/// What the Viewer opens. A drawing in SVG is a text.
const VIEWER_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "pdf"];

/// Decided by the name, because asking the OS to read a picture shows an error. A name without an
/// ending, such as `Makefile`, is usually text.
pub fn is_text(name: &str) -> bool {
    has_colors(name) || ending(name).is_none_or(|ending| TEXT_ENDINGS.contains(&ending.as_str()))
}

/// Files that are no text, but have an app that opens them.
pub fn is_office_file(name: &str) -> bool {
    ending(name).is_some_and(|it| ["docx", "docm", "xlsx", "xlsm"].contains(&it.as_str()))
}

fn is_document(name: &str) -> bool {
    is_text(name) || is_office_file(name)
}

/// The app for a text or an office file: documents are for Write, notes for Notes, tables for Sheets, and all others for
/// Code.
fn app_for_document(name: &str) -> &'static str {
    match ending(name).as_deref() {
        Some("md" | "docx" | "docm") => "write",
        Some("txt") => "notes",
        Some("csv" | "xlsx" | "xlsm") => "sheets",
        _ => "code",
    }
}

pub fn is_viewable(name: &str) -> bool {
    ending(name).is_some_and(|ending| VIEWER_ENDINGS.contains(&ending.as_str()))
}

pub fn file_icon(name: &str, is_dir: bool) -> IconName {
    if is_dir {
        return IconName::Folder;
    }
    if name.ends_with(ENDING) {
        return IconName::Apps;
    }
    if name.ends_with(SKILL_ENDING) || name == SKILL_FILE {
        return IconName::Feather;
    }
    let is_picture = |ending: String| PICTURE_ENDINGS.contains(&ending.as_str());
    if app_for_document(name) == "sheets" {
        return IconName::Table;
    }
    if ending(name).is_some_and(is_picture) { IconName::Picture } else { IconName::File }
}

/// The payload of the `os.open` that opens something in the workspace: a document in the app for its kind, a
/// picture or PDF in the Viewer, a package in the App drawer, and the rest in Files: a folder from the inside, a file selected.
pub fn opens_path(path: &str, is_dir: bool) -> Value {
    let name = path.rsplit('/').next().unwrap_or_default();
    let (app, msg_type) = match name {
        _ if is_dir => (FILES_ID, "show"),
        name if name.ends_with(ENDING) || name.ends_with(SKILL_ENDING) => {
            (DRAWER_ID, "look_at_file")
        }
        name if is_viewable(name) => (VIEWER_ID, "open_file"),
        name if is_document(name) => (app_for_document(name), "open_file"),
        _ => (FILES_ID, "show"),
    };
    let message = json!({ "msg_type": msg_type, "payload": { "path": path, "is_dir": is_dir } });
    json!({ "app": app, "reuse": true, "message": message })
}

fn ending(name: &str) -> Option<String> {
    name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_opens_in_the_app_for_it() {
        let app = |path: &str| opens_path(path, false)["app"].as_str().unwrap().to_string();
        let files = ["a/Plan.docx", "Plan.md", "b.XLSX", "b.csv", "a.txt", "a.rs", "a.zip"];
        let apps = ["write", "write", "sheets", "sheets", "notes", "code", FILES_ID];
        assert_eq!(files.map(app), apps);
        assert_eq!(opens_path("folder.docx", true)["app"], FILES_ID);
    }
}

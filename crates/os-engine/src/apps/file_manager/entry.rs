//! A file or folder in the table, what its name says about it, and the paths of the workspace as
//! Files, the Viewer and the Terminal write them.

use os_core::{IconName, Message, to_translate, tr};
use serde::{Deserialize, Serialize};

use crate::apps::file_kinds::{file_icon, is_office_file, is_text, is_viewable};

/// The workspace itself, as a folder. Other paths are relative to it, such as `photos/sea.jpg`.
pub const ROOT: &str = ".";
/// The OS does not read larger files.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MONTHS: [&str; 12] = [
    to_translate("Jan"),
    to_translate("Feb"),
    to_translate("Mar"),
    to_translate("Apr"),
    to_translate("May"),
    to_translate("Jun"),
    to_translate("Jul"),
    to_translate("Aug"),
    to_translate("Sep"),
    to_translate("Oct"),
    to_translate("Nov"),
    to_translate("Dec"),
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Such as `2026-12-25 19:30`.
    #[serde(default)]
    pub changed: String,
}

impl Entry {
    pub fn is_text(&self) -> bool {
        !self.is_dir && self.size <= MAX_FILE_BYTES && is_text(&self.name)
    }

    /// Whether an app shows it as a document that people can change.
    pub fn is_document(&self) -> bool {
        self.is_text() || !self.is_dir && is_office_file(&self.name)
    }

    pub fn is_viewable(&self) -> bool {
        !self.is_dir && is_viewable(&self.name)
    }

    pub fn icon(&self) -> IconName {
        file_icon(&self.name, self.is_dir)
    }

    pub fn size_text(&self) -> String {
        if self.is_dir { String::new() } else { size_text(self.size) }
    }
}

/// `2026-12-25 19:30` becomes `25 Dec 2026, 19:30`.
pub fn day_text(time: &str) -> String {
    let parts: Vec<&str> = time.split([' ', '-']).collect();
    let [year, month, day, time] = parts[..] else { return String::new() };
    let month = month.parse::<usize>().ok().and_then(|month| MONTHS.get(month.checked_sub(1)?));
    let day = day.trim_start_matches('0');
    month.map_or(String::new(), |month| format!("{day} {} {year}, {time}", tr(month)))
}

pub fn size_text(size: u64) -> String {
    match size {
        0..1024 => format!("{size} B"),
        _ if size < 1024 * 1024 => format!("{} KB", size.div_ceil(1024)),
        _ => format!("{} MB", size.div_ceil(1024 * 1024)),
    }
}

/// The entries of the folder that came with `dir_listed`.
pub fn listed_entries(msg: &Message) -> Vec<Entry> {
    let entries = msg.payload.get("entries").cloned().unwrap_or_default();
    serde_json::from_value(entries).unwrap_or_default()
}

/// The path of a name in a folder.
pub fn within(folder: &str, name: &str) -> String {
    if folder == ROOT { name.into() } else { format!("{folder}/{name}") }
}

/// The folder that holds a file or a folder. The workspace is its own parent.
pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or(ROOT, |(parent, _)| parent)
}

/// The folder of a path, and the name in it.
pub fn folder_and_name(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or((ROOT, path))
}

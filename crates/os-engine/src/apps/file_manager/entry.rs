//! A file or folder in the table, and what its name says about it.

use os_core::IconName;
use serde::{Deserialize, Serialize};

/// The OS does not read larger files.
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Endings of files that are safe to show as text.
const TEXT_ENDINGS: [&str; 24] = [
    "txt", "md", "csv", "tsv", "json", "jsonl", "lua", "rs", "py", "js", "ts", "sh", "c", "h",
    "html", "css", "xml", "svg", "toml", "yaml", "yml", "ini", "conf", "log",
];

const PICTURE_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];
/// What the Viewer opens. A drawing in SVG is a text.
const VIEWER_ENDINGS: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "pdf"];
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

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
    /// Decided by the name, because asking the OS to read a picture shows an error. A name without
    /// an ending, such as `Makefile`, is usually text.
    pub fn is_text(&self) -> bool {
        !self.is_dir
            && self.size <= MAX_FILE_BYTES
            && self.ending().is_none_or(|ending| TEXT_ENDINGS.contains(&ending.as_str()))
    }

    pub fn is_viewable(&self) -> bool {
        !self.is_dir && self.ending().is_some_and(|it| VIEWER_ENDINGS.contains(&it.as_str()))
    }

    fn ending(&self) -> Option<String> {
        self.name.rsplit_once('.').map(|(_, ending)| ending.to_lowercase())
    }

    pub fn icon(&self) -> IconName {
        let is_picture = |ending: String| PICTURE_ENDINGS.contains(&ending.as_str());
        match self {
            Entry { is_dir: true, .. } => IconName::Folder,
            _ if self.ending().is_some_and(is_picture) => IconName::Picture,
            _ => IconName::File,
        }
    }

    /// `2026-12-25 19:30` becomes `25 Dec 2026, 19:30`.
    pub fn changed_text(&self) -> String {
        let parts: Vec<&str> = self.changed.split([' ', '-']).collect();
        let [year, month, day, time] = parts[..] else { return String::new() };
        let month = month.parse::<usize>().ok().and_then(|month| MONTHS.get(month.checked_sub(1)?));
        let day = day.trim_start_matches('0');
        month.map_or(String::new(), |month| format!("{day} {month} {year}, {time}"))
    }

    pub fn size_text(&self) -> String {
        match self.size {
            _ if self.is_dir => String::new(),
            size @ 0..1024 => format!("{size} B"),
            size if size < 1024 * 1024 => format!("{} KB", size.div_ceil(1024)),
            size => format!("{} MB", size.div_ceil(1024 * 1024)),
        }
    }
}

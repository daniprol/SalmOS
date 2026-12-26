//! A file or folder in the table, and what its name says about it.

use os_core::{IconName, to_translate, tr};
use serde::{Deserialize, Serialize};

use crate::apps::file_kinds::{file_icon, is_text, is_viewable};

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

    pub fn is_viewable(&self) -> bool {
        !self.is_dir && is_viewable(&self.name)
    }

    pub fn icon(&self) -> IconName {
        file_icon(&self.name, self.is_dir)
    }

    /// `2026-12-25 19:30` becomes `25 Dec 2026, 19:30`.
    pub fn changed_text(&self) -> String {
        let parts: Vec<&str> = self.changed.split([' ', '-']).collect();
        let [year, month, day, time] = parts[..] else { return String::new() };
        let month = month.parse::<usize>().ok().and_then(|month| MONTHS.get(month.checked_sub(1)?));
        let day = day.trim_start_matches('0');
        month.map_or(String::new(), |month| format!("{day} {} {year}, {time}", tr(month)))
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

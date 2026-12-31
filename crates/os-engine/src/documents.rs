//! The documents that windows have open. The OS holds them, and not the apps: an app only names a path, and
//! gets the part that is on the screen, see [`showing`]. Every change is a [`os_core::Step`], from the
//! person's keys, from an app or from an agent, and goes through the gate as [`os_core::Command::EditDocument`].
//!
//! **The disk is the truth.** What somebody types is saved by itself a moment later, and always before
//! anything else happens: before another message, and before a command that looks at files or changes
//! them. After a file has changed, the document is read again. So nobody can work with an old text.
//!
//! - [`document`]: one document, and steps by people who saw an older version.
//! - [`editing`]: the commands and messages, and undo.
//! - [`exporting`]: a document as a PDF.
//! - [`finding`]: finding words and replacing them.
//! - [`formats`]: files that are no text, such as those of other office programs, and [`original`]: what a
//!   document keeps of such a file.
//! - [`as_text`]: the same files for agents, and new ones.
//! - [`comparing`]: what is different from another version, such as an agent's copy.
//! - [`filling`]: the rest of a column, like its first cells.
//! - [`page_tables`]: rows and columns in the tables of a page.
//! - [`pictures`]: those of such a file.
//! - [`keeping`]: reading, saving, and what happens when another program changes a file.
//! - [`showing`]: what a widget gets, and what an app hears.
//! - [`describing`]: what an agent learns about the documents of a window.
//! - [`spelling`]: the words that are spelled wrong.
//! - [`styling`]: styles from buttons, and what is in a document.
//! - [`tracing`]: what a change did, and how to take it back, after others came.
//! - [`colors`]: the colors of code.
//! - [`table`]: what is different in a table, and [`calculating`] for its formulas.

pub(crate) mod as_text;
mod calculating;
#[cfg(test)]
mod calculating_tests;
mod colors;
mod commenting;
#[cfg(test)]
mod commenting_tests;
mod comparing;
mod describing;
mod document;
mod editing;
mod exporting;
mod filling;
mod finding;
#[cfg(test)]
mod format_tests;
mod formats;
#[cfg(test)]
mod inserting_tests;
mod keeping;
mod languages;
mod original;
mod page_tables;
mod pictures;
mod showing;
mod spelling;
#[cfg(test)]
mod spelling_tests;
mod styling;
mod table;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod tests;
pub(crate) mod tracing;

use std::collections::{BTreeMap, BTreeSet};

use os_core::{Actor, Line, OsError, Selection, tr};

pub(crate) use calculating::is_table;
pub(crate) use comparing::{Change, changes};
use document::Document;
#[cfg(test)]
pub(crate) use format_tests::toy_format;
pub(crate) use formats::{ReadFile, WrittenFile};
pub(crate) use keeping::in_copy;
pub use pictures::AddedPicture;
pub(crate) use pictures::FoundPictures;
pub(crate) use table::AskedRow;

/// This message tells an app about a document that it has open, whenever something about it changes:
/// `{ path, lines, version, saved, problem?, selection? }`
pub(crate) const DOCUMENT: &str = "document";
pub(crate) const DOCUMENT_OUTLINE: &str = "document_outline";

#[derive(Default)]
pub(crate) struct Documents {
    /// Which window may show and change which file, by its path from the workspace folder.
    opened: BTreeSet<(String, String)>,
    /// By path.
    loaded: BTreeMap<String, Document>,
    /// What people look at. There is one for each person, because two can look at different parts.
    looks: BTreeMap<Place, Look>,
    /// Whose words were looked up.
    checked: Vec<spelling::Checked>,
}

/// A widget on a window, and who looks at it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Place {
    window: String,
    widget: String,
    who: String,
}

#[derive(Debug, Clone, Default)]
struct Look {
    path: String,
    /// The sheet of a book. Then the lines are counted from its first row.
    sheet: String,
    /// The lines on the screen, and some around them.
    first: usize,
    count: usize,
    selection: Selection,
    /// What is selected comes from writing, and not from going there.
    is_typing: bool,
}

/// Whether the name is one of a language that has colors.
pub(crate) fn has_colors(name: &str) -> bool {
    languages::Language::of_file(name).is_some()
}

/// The one name of a file here: `a/b.txt` for `./a//b.txt`.
pub(crate) fn plain(path: &str) -> String {
    let parts = path.split('/').filter(|part| !matches!(*part, "" | "."));
    parts.collect::<Vec<_>>().join("/")
}

impl Documents {
    fn may_use(&self, window_id: &str, path: &str) -> bool {
        self.opened.contains(&(window_id.into(), path.into()))
    }

    /// Whether a window shows this file.
    pub(crate) fn has_open(&self, window_id: &str, path: &str) -> bool {
        self.may_use(window_id, path)
    }

    /// The files that a window shows.
    pub(crate) fn opened_in(&self, window_id: &str) -> impl Iterator<Item = &str> {
        let opened = self.opened.iter().filter(move |(window, _)| window == window_id);
        opened.map(|(_, path)| path.as_str())
    }

    /// What the person at this computer has selected in a file that a window shows.
    pub(crate) fn selected_in(&self, window_id: &str, path: &str) -> Option<Selection> {
        self.look_at_path(window_id, path, &Actor::Human).map(|look| look.selection)
    }

    /// Whether it is here, or on its way.
    fn can_show(&self, path: &str) -> bool {
        self.loaded.get(path).is_some_and(|it| it.is_reading || it.problem.is_empty())
    }

    /// The document at a whole path, for a window that has it open.
    fn opened_by(&self, window_id: &str, path: &str) -> Result<&Document, OsError> {
        let document = self.loaded.get(path).filter(|_| self.may_use(window_id, path));
        document.ok_or_else(|| OsError::Invalid(tr("This document is not open").into()))
    }

    /// The document at a whole path that a window has open.
    pub(crate) fn shown_to(&self, window_id: &str, path: &str) -> Option<&Document> {
        self.opened_by(window_id, path).ok().filter(|it| it.problem.is_empty())
    }

    /// The lines at a whole path, when a window has it open.
    pub(crate) fn open_lines(&self, path: &str) -> Option<&[Line]> {
        self.loaded.get(path).filter(|it| it.problem.is_empty()).map(Document::lines)
    }

    /// The windows that have a document open.
    fn windows_of(&self, path: &str) -> Vec<String> {
        let opened = self.opened.iter().filter(|(_, it)| it == path);
        opened.map(|(window, _)| window.clone()).collect()
    }

    /// What somebody looks at in one widget of a window.
    fn look_in_widget(&self, window_id: &str, widget: &str, who: &Actor) -> Option<&Look> {
        let place = Place { window: window_id.into(), widget: widget.into(), who: who.to_string() };
        self.looks.get(&place)
    }

    /// What somebody looks at in a window, in the first of its widgets that shows this path.
    fn look_at_path(&self, window_id: &str, path: &str, who: &Actor) -> Option<&Look> {
        let who = who.to_string();
        for (place, look) in &self.looks {
            if place.window == window_id && place.who == who && look.path == path {
                return Some(look);
            }
        }
        None
    }
}

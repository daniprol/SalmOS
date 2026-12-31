//! Documents and their files: reading, saving, and noticing that somebody else wrote the file.

use os_core::document::lines_of;
use os_core::document::sheets::is_book;
use os_core::{Actor, BranchState, ChangeKind, Line, Message, OsError, tr, tr_with};
use serde_json::json;

use super::{Document, Documents};
use crate::effects::{Stamp, Workspace};
use crate::history::Author;
use crate::runtime::Runtime;

/// How long after the last key a document is saved.
const SAVE_AFTER_MS: u64 = 1000;
/// The name of `opened` among the store's values.
const OPENED: &str = "documents";

impl Runtime {
    /// Lets a window show and change a file. Fails when it can't be read.
    pub(super) fn open_for(&mut self, window_id: &str, path: &str) -> Result<(), OsError> {
        if self.has_format(path) && !self.documents.can_show(path) {
            self.read_soon(path)
        } else {
            self.load_document(path)?;
            self.find_pictures(path);
        }
        if self.documents.opened.insert((window_id.into(), path.into())) {
            self.save_opened_documents();
        }
        Ok(())
    }

    /// The window doesn't show it any more, and nothing is held for it. What can't be saved stays, and the next
    /// command tries again. A file that is no text goes when it is saved, without anybody waiting for that.
    pub(super) fn close_for(&mut self, window_id: &str, path: &str) {
        self.save_documents();
        let is_stuck = |it: &Document| !it.is_saved() && it.original.is_none();
        if self.documents.loaded.get(path).is_some_and(is_stuck) {
            return;
        }
        if self.documents.opened.remove(&(window_id.into(), path.into())) {
            self.documents.looks.retain(|place, it| place.window != window_id || it.path != path);
            self.drop_unused_documents();
            self.save_opened_documents();
        }
    }

    /// Where a document really is, and its path there: in the person's files, or for `copy-3:/src/main.rs` in a
    /// copy that an agent made and that waits for the person.
    pub(super) fn place_of<'p>(&self, path: &'p str) -> Result<(&Workspace, &'p str), OsError> {
        let Some((copy, inside)) = in_copy(path) else { return Ok((&self.workspace, path)) };
        self.branches.out_of_reach(copy)?;
        let entry = self
            .branches
            .get(copy)
            .filter(|it| matches!(it.branch.state, BranchState::Ready | BranchState::Working));
        let workspace = entry.and_then(|it| it.workspace.as_ref());
        let workspace =
            workspace.ok_or_else(|| OsError::File(tr("this copy is not open any more").into()))?;
        Ok((workspace, inside))
    }

    pub(super) fn read_document(&self, path: &str) -> Result<(String, Option<Stamp>), OsError> {
        let (workspace, path) = self.place_of(path)?;
        workspace.read_document(path)
    }

    /// The lines of a document, or of a file that is not open.
    pub(crate) fn lines_now(&self, path: &str) -> Option<Vec<Line>> {
        match self.documents.loaded.get(path).filter(|it| it.problem.is_empty()) {
            Some(document) => Some(document.lines().to_vec()),
            None if self.has_format(path) => Some(self.read_work(path).ok()?().result.ok()?.1),
            None => Some(lines_of(&self.read_document(path).ok()?.0)),
        }
    }

    /// The same for a file whose lines have no other words than their own, such as a Word file. An Excel file has formulas
    /// that name its rows.
    pub(crate) fn lines_to_edit(&self, path: &str) -> Option<Vec<Line>> {
        self.lines_now(path).filter(|lines| !is_book(lines))
    }

    pub(super) fn load_document(&mut self, path: &str) -> Result<(), OsError> {
        if !self.documents.loaded.get(path).is_some_and(|it| it.problem.is_empty()) {
            if self.has_format(path) {
                return self.read_now(path);
            }
            let (text, stamp) = self.read_document(path)?;
            self.documents.loaded.insert(path.into(), Document::new(path, &text, stamp));
        }
        Ok(())
    }

    /// Reads the documents of windows that came back, after a start or after undo opened one again.
    pub(crate) fn load_documents(&mut self) {
        let Documents { opened, loaded, .. } = &self.documents;
        let is_missing = |(window, path): &&(String, String)| {
            !loaded.contains_key(path) && self.windows.get(window).is_some()
        };
        let missing: Vec<String> =
            opened.iter().filter(is_missing).map(|(_, path)| path.clone()).collect();
        for path in missing {
            if self.has_format(&path) {
                self.read_soon(&path);
                continue;
            }
            let document = match self.read_document(&path) {
                Ok((text, stamp)) => Document::new(&path, &text, stamp),
                Err(error) => Document::with_problem(&path, in_words(error)),
            };
            self.documents.loaded.insert(path, document);
        }
    }

    /// Saves what was typed. Called before anything else happens, so that a file never has less than the
    /// screen shows. Those that are no text come later, see [`super::formats`].
    pub(crate) fn save_documents(&mut self) {
        let unsaved = |(path, it): (&String, &Document)| {
            (!it.is_saved() && it.original.is_none()).then(|| path.clone())
        };
        let paths: Vec<String> = self.documents.loaded.iter().filter_map(unsaved).collect();
        for path in &paths {
            self.save_document(path);
        }
        if !paths.is_empty() {
            self.announce_changed_files();
        }
    }

    /// Saves everything now, because somebody looks at the files.
    pub(crate) fn save_all_documents(&mut self) {
        self.save_documents();
        let unsaved = |(path, it): (&String, &Document)| (!it.is_saved()).then(|| path.clone());
        let paths: Vec<String> = self.documents.loaded.iter().filter_map(unsaved).collect();
        paths.iter().for_each(|path| self.save_now(path));
    }

    /// The same for those where nobody has typed for a moment.
    pub(crate) fn save_documents_soon(&mut self) {
        let now = (self.clock)();
        let is_due = |it: &Document| it.edited_ms.is_some_and(|at| at + SAVE_AFTER_MS <= now);
        if self.documents.loaded.values().any(is_due) {
            self.save_documents();
            let due = |(path, it): (&String, &Document)| is_due(it).then(|| path.clone());
            let paths: Vec<String> = self.documents.loaded.iter().filter_map(due).collect();
            paths.iter().for_each(|path| self.save_soon(path));
            self.settle_and_show_errors();
        }
    }

    fn save_document(&mut self, path: &str) {
        self.renew_document(path);
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        // When it fails, it is tried again after the next key and before the next command.
        document.edited_ms = None;
        let text = document.text();
        let saved = match self.place_of(path) {
            Ok((workspace, path)) => workspace.save_document(path, &text),
            Err(error) => Err(error),
        };
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        match saved {
            Ok(stamp) => document.saved(stamp),
            Err(error) => {
                for window_id in self.documents.windows_of(path) {
                    self.set_error(&window_id, Some(error.to_string()));
                }
            }
        }
        self.announce_document(path);
    }

    /// Looks whether files have changed. Called after everything in SalmOS that changes files, and when the
    /// computer says that another program did.
    pub(crate) fn renew_documents(&mut self) {
        let paths: Vec<String> = self.documents.loaded.keys().cloned().collect();
        for path in paths {
            self.renew_document(&path);
        }
    }

    pub(super) fn renew_document(&mut self, path: &str) {
        let Some(document) = self.documents.loaded.get(path) else { return };
        if document.is_reading {
            return;
        }
        let stamp = self.place_of(path).ok().and_then(|(workspace, path)| workspace.stamp(path));
        if stamp == document.stamp && (stamp.is_some() || !document.problem.is_empty()) {
            return;
        }
        if stamp.is_some() && self.has_format(path) {
            return self.read_soon(path);
        }
        let version = document.version;
        let read = self.read_document(path);
        let sources = self.foreign_file(path);
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        let kept = match read {
            Ok((text, stamp)) => document.renew(&text, stamp),
            // It is written again with what was typed.
            Err(_) if !document.is_saved() && stamp.is_none() => {
                document.stamp = None;
                return;
            }
            Err(error) => {
                document.fail(in_words(error));
                None
            }
        };
        let is_new = document.version != version;
        if let Some(step) = kept {
            self.tell_about_conflict(path, step);
        }
        if is_new {
            for window_id in self.documents.windows_of(path) {
                self.mark_window(&window_id, &sources);
            }
            self.announce_document(path);
        }
    }

    /// Another program changed the lines that the person was typing in. Their text stays, and the history
    /// gets a change that leads back to the other one, so nothing is lost.
    fn tell_about_conflict(&mut self, path: &str, step: os_core::Step) {
        let kind = ChangeKind::Edited { path: path.into(), steps: vec![step], file: None };
        let label = tr_with("Kept what was typed in {path}", &[("path", &path)]);
        let windows = self.documents.windows_of(path);
        let window_id = windows.first().cloned().unwrap_or_default();
        let by = Author::from(Actor::System);
        // It is a step of its own, so that the first undo shows only the other text.
        let note = Message::new(Actor::System, &window_id, "os.kept", json!({ "path": path }));
        let recorded =
            self.log(note).and_then(|event| self.record(event.seq, &by, &window_id, label, kind));
        let text = tr_with(
            "Another program changed {path} while you were typing. Your text stays. Undo shows the other one.",
            &[("path", &path)],
        );
        self.set_error(&window_id, Some(recorded.err().map_or(text, |error| error.to_string())));
    }

    pub(crate) fn load_opened_documents(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(OPENED)?;
        self.documents.opened =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_opened_documents(&mut self) {
        if let Err(error) = self.store.set_value(OPENED, &json!(self.documents.opened)) {
            self.show_error("", error.to_string());
        }
    }

    /// A window has closed. Undo can bring it back, so what it had open is not forgotten.
    pub(crate) fn put_documents_away(&mut self, window_id: &str) {
        self.documents.looks.retain(|place, _| place.window != window_id);
        let shown = self.documents.opened.iter().filter(|(window, _)| window == window_id);
        for path in shown.map(|(_, path)| path.clone()).collect::<Vec<_>>() {
            self.forget_seen_file(&path);
        }
        self.drop_unused_documents();
    }

    /// Undo and agents change files that no window shows.
    pub(crate) fn drop_unused_documents(&mut self) {
        let Documents { opened, loaded, .. } = &mut self.documents;
        loaded.retain(|path, document| {
            // It is still being saved.
            if document.original.is_some() && !document.is_saved() {
                return true;
            }
            let mut windows = opened.iter().filter(|(_, it)| it == path);
            windows.any(|(window, _)| self.windows.get(window).is_some())
        });
    }

    /// A new window has the id of an older one.
    pub(crate) fn forget_documents(&mut self, window_id: &str) {
        let before = self.documents.opened.len();
        self.documents.opened.retain(|(window, _)| window != window_id);
        if self.documents.opened.len() < before {
            self.save_opened_documents();
        }
    }
}

/// `notes.txt does not exist`, without `file error`.
pub(super) fn in_words(error: OsError) -> String {
    if let OsError::File(text) = error { text } else { error.to_string() }
}

/// The copy and the path in it, for the path of a document in an agent's copy.
pub(crate) fn in_copy(path: &str) -> Option<(&str, &str)> {
    let (copy, inside) = path.split_once(":/")?;
    let number = copy.strip_prefix("copy-")?;
    let is_one = !number.is_empty() && number.bytes().all(|it| it.is_ascii_digit());
    is_one.then_some((copy, inside))
}

#[cfg(test)]
mod tests {
    use super::in_copy;

    #[test]
    fn only_a_whole_path_leads_into_a_copy() {
        assert_eq!(in_copy("copy-3:/src/a.rs"), Some(("copy-3", "src/a.rs")));
        // An app that may use one folder has it before all of its paths.
        for path in ["shop/copy-3:/a.rs", "copy-3/a.rs", "copy-:/a.rs", "copy-x:/a.rs", "a.rs"] {
            assert_eq!(in_copy(path), None, "{path}");
        }
    }
}

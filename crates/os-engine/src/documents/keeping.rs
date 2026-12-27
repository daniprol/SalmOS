//! Documents and their files: reading, saving, and noticing that somebody else wrote the file.

use os_core::{Actor, ChangeKind, Message, OsError, tr_with};
use serde_json::json;

use super::{Document, Documents};
use crate::history::Author;
use crate::runtime::Runtime;

/// How long after the last key a document is saved.
const SAVE_AFTER_MS: u64 = 1000;
/// The name of `opened` among the store's values.
const OPENED: &str = "documents";

impl Runtime {
    /// Lets a window show and change a file. Fails when it can't be read.
    pub(super) fn open_for(&mut self, window_id: &str, path: &str) -> Result<(), OsError> {
        self.load_document(path)?;
        if self.documents.opened.insert((window_id.into(), path.into())) {
            self.save_opened_documents();
        }
        Ok(())
    }

    pub(super) fn load_document(&mut self, path: &str) -> Result<(), OsError> {
        if !self.documents.loaded.get(path).is_some_and(|it| it.problem.is_empty()) {
            let (text, stamp) = self.workspace.read_document(path)?;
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
            let document = match self.workspace.read_document(&path) {
                Ok((text, stamp)) => Document::new(&path, &text, stamp),
                Err(error) => Document::with_problem(&path, in_words(error)),
            };
            self.documents.loaded.insert(path, document);
        }
    }

    /// Saves what was typed. Called before anything else happens, so that a file never has less than the
    /// screen shows.
    pub(crate) fn save_documents(&mut self) {
        let unsaved = |(path, it): (&String, &Document)| (!it.is_saved()).then(|| path.clone());
        let paths: Vec<String> = self.documents.loaded.iter().filter_map(unsaved).collect();
        for path in &paths {
            self.save_document(path);
        }
        if !paths.is_empty() {
            self.announce_changed_files();
        }
    }

    /// The same for those where nobody has typed for a moment.
    pub(crate) fn save_documents_soon(&mut self) {
        let now = (self.clock)();
        let is_due = |it: &Document| it.edited_ms.is_some_and(|at| at + SAVE_AFTER_MS <= now);
        if self.documents.loaded.values().any(is_due) {
            self.save_documents();
            self.settle_and_show_errors();
        }
    }

    fn save_document(&mut self, path: &str) {
        self.renew_document(path);
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        // When it fails, it is tried again after the next key and before the next command.
        document.edited_ms = None;
        let text = document.text();
        match self.workspace.save_document(path, &text) {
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

    fn renew_document(&mut self, path: &str) {
        let Some(document) = self.documents.loaded.get(path) else { return };
        let stamp = self.workspace.stamp(path);
        if stamp == document.stamp && (stamp.is_some() || !document.problem.is_empty()) {
            return;
        }
        let version = document.version;
        let read = self.workspace.read_document(path);
        let sources = self.foreign_file(path);
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        let kept = match read {
            Ok((text, stamp)) => document.renew(&text, stamp),
            // It is written again with what was typed.
            Err(_) if !document.is_saved() && stamp.is_none() => return document.stamp = None,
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
        let kind = ChangeKind::Edited { path: path.into(), steps: vec![step] };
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
        self.drop_unused_documents();
    }

    /// Undo and agents change files that no window shows.
    pub(super) fn drop_unused_documents(&mut self) {
        let Documents { opened, loaded, .. } = &mut self.documents;
        loaded.retain(|path, _| {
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
fn in_words(error: OsError) -> String {
    if let OsError::File(text) = error { text } else { error.to_string() }
}

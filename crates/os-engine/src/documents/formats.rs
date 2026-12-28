//! Documents that are no text, see [`os_core::FileFormat`]. An adapter reads and writes them, and that takes time. So
//! it happens in the background, while the person goes on:
//!
//! - A document opens at once and says that it is being read. Its lines come later.
//! - It is saved a moment after the last key and not before every other message. Whatever looks at files or
//!   changes them waits for it all the same.
//! - All saves start from the bytes that were read, so a file never gets worse from save to save.
//! - A save that would lose something does not happen. The file stays as it was, the window says why, and the
//!   person can go on or undo.

use os_core::document::sheets::is_book;
use os_core::{Actor, FileFormat, Line, OsError, tr, tr_with};

use super::Document;
use super::keeping::in_words;
use super::original::Original;
use super::pictures::brings_objects;
use crate::effects::Stamp;
use crate::jobs::JobResult;
use crate::runtime::Runtime;

/// What came out of reading a file.
pub struct ReadFile {
    path: String,
    /// The file as it was just before.
    stamp: Option<Stamp>,
    pub(super) result: Result<(Original, Vec<Line>), OsError>,
}

/// The new bytes of a file, which are not in it yet.
pub struct WrittenFile {
    path: String,
    version: u64,
    result: Result<Vec<u8>, OsError>,
}

impl Runtime {
    pub(super) fn format_of(&self, path: &str) -> Option<&FileFormat> {
        let (_, ending) = path.rsplit_once('.')?;
        let ending = ending.to_lowercase();
        self.formats.iter().find(|format| format.endings.contains(&ending.as_str()))
    }

    pub(crate) fn has_format(&self, path: &str) -> bool {
        self.format_of(path).is_some()
    }

    pub(super) fn read_work(
        &self,
        path: &str,
    ) -> Result<impl FnOnce() -> ReadFile + Send + use<>, OsError> {
        let missing = || OsError::File(tr("this file can't be opened").into());
        let format = self.format_of(path).ok_or_else(missing)?.clone();
        let (workspace, inside) = self.place_of(path)?;
        let (workspace, inside, path) = (workspace.clone(), inside.to_string(), path.to_string());
        Ok(move || {
            let stamp = workspace.stamp(&inside);
            let bytes = workspace.read_whole_document(&inside);
            ReadFile { path, stamp, result: bytes.and_then(|bytes| Original::new(format, bytes)) }
        })
    }

    /// Reads a document in the background. When it is open already, it stays as it is until then.
    pub(super) fn read_soon(&mut self, path: &str) {
        let opening = || Document::with_problem(path, tr("Opening…").into());
        let document = self.documents.loaded.entry(path.into()).or_insert_with(opening);
        if document.is_reading {
            return;
        }
        document.is_reading = true;
        // The bytes that a save began with are not the file any more.
        document.stop_saving();
        let path = path.to_string();
        match self.read_work(&path) {
            Ok(work) => self.jobs.spawn(work, move |result| {
                let broken =
                    |crash| ReadFile { path, stamp: None, result: Err(OsError::File(crash)) };
                JobResult::DocumentRead(Box::new(result.unwrap_or_else(broken)))
            }),
            Err(error) => self.document_read(ReadFile { path, stamp: None, result: Err(error) }),
        }
    }

    /// The same for somebody who can't wait, such as undo in a file that no window shows.
    pub(super) fn read_now(&mut self, path: &str) -> Result<(), OsError> {
        let ReadFile { stamp, result, .. } = self.read_work(path)?();
        let (original, lines) = result?;
        let mut document = Document::new(path, "", stamp);
        document.replace_lines(lines);
        document.original = Some(original);
        self.documents.loaded.insert(path.into(), document);
        Ok(())
    }

    /// Takes in the lines of a file. It can be one that another program changed while it was open here.
    pub(crate) fn document_read(&mut self, read: ReadFile) {
        let ReadFile { path, stamp, result } = read;
        let (now, sources) = ((self.clock)(), self.foreign_file(&path));
        let Some(document) = self.documents.loaded.get_mut(&path) else { return };
        // Somebody who couldn't wait was faster.
        if !std::mem::take(&mut document.is_reading) {
            return;
        }
        let mut is_all_there = true;
        match result {
            Ok((original, lines)) => is_all_there = document.begin_again(original, lines),
            Err(error) => document.fail(in_words(error)),
        }
        document.stamp = stamp;
        document.edited_ms = (!document.is_saved()).then_some(now);
        for window_id in self.documents.windows_of(&path) {
            self.mark_window(&window_id, &sources);
            if !is_all_there {
                let text = tr_with(
                    "Another program changed {path} while you were typing. Some of what you typed is not in it.",
                    &[("path", &path)],
                );
                self.set_error(&window_id, Some(text));
            }
        }
        self.announce_document(&path);
        self.find_pictures(&path);
        // It can have changed again in the meantime.
        self.renew_document(&path);
    }

    /// Begins to save a document, unless that is happening already or has no chance.
    pub(super) fn save_soon(&mut self, path: &str) {
        self.renew_document(path);
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        document.edited_ms = None;
        let Some((version, work)) = document.begin_saving() else { return };
        let path = path.to_string();
        self.jobs.spawn(work, move |result| {
            let result = result.unwrap_or_else(|crash| Err(OsError::File(crash)));
            JobResult::DocumentWritten(Box::new(WrittenFile { path, version, result }))
        });
    }

    /// The same for somebody who needs the file as it is now.
    pub(super) fn save_now(&mut self, path: &str) {
        self.renew_document(path);
        // Another program was faster. What was typed goes into its file.
        if self.documents.loaded.get(path).is_some_and(|it| it.is_reading)
            && let Ok(work) = self.read_work(path)
        {
            self.document_read(work());
        }
        let Some(document) = self.documents.loaded.get_mut(path) else { return };
        document.edited_ms = None;
        // A save in the background would be too late. Its result finds that it is not needed any more.
        document.stop_saving();
        let Some((version, work)) = document.begin_saving() else { return };
        self.document_written(WrittenFile { path: path.into(), version, result: work() });
    }

    /// Puts the new bytes into the file. Only this thread does it, so nothing else happens to the file in between.
    pub(crate) fn document_written(&mut self, written: WrittenFile) {
        let WrittenFile { path, version, result } = written;
        let is_wanted = |it: &Document| it.original.as_ref()?.saving.as_ref().map(|(it, _)| *it);
        if self.documents.loaded.get(&path).and_then(is_wanted) != Some(version) {
            return;
        }
        // When another program was faster, this one waits until its lines are here.
        self.renew_document(&path);
        if self.documents.loaded.get(&path).is_none_or(|it| it.is_reading) {
            return;
        }
        let saved = result.and_then(|bytes| {
            let (workspace, inside) = self.place_of(&path)?;
            workspace.save_whole_document(inside, &bytes)
        });
        let now = (self.clock)();
        let Some(document) = self.documents.loaded.get_mut(&path) else { return };
        // What was typed while it was being saved is saved next.
        match saved {
            Ok(stamp) => {
                document.file_is_written(stamp);
                document.edited_ms = (!document.is_saved()).then_some(now);
                self.announce_changed_files();
            }
            Err(error) => {
                let reason = in_words(error);
                document.refuse(version, reason.clone());
                document.edited_ms = (document.version != version).then_some(now);
                let windows = self.documents.windows_of(&path);
                // Its window has closed or shows another file. It stays as it is until somebody opens it again.
                if windows.is_empty() {
                    self.show_error("", format!("{path}: {reason}"));
                }
                for window_id in windows {
                    self.set_error(&window_id, Some(reason.clone()));
                }
            }
        }
        self.announce_document(&path);
        self.drop_unused_documents();
    }
}

impl Document {
    /// Whether its lines say themselves what they look like, as in a Word file.
    pub(super) fn is_rich(&self) -> bool {
        self.original.is_some() && !is_book(self.lines())
    }

    /// The number of the bytes that its lines came from, when it is no text.
    pub(super) fn file(&self) -> Option<u64> {
        self.original.as_ref().map(|original| original.file)
    }

    /// Begins with what is in the file now. What was typed and is not in it yet is typed again, and the
    /// answer is whether that was possible.
    fn begin_again(&mut self, original: Original, lines: Vec<Line>) -> bool {
        self.stop_saving();
        self.problem.clear();
        self.replace_lines(lines);
        self.original = Some(original);
        // These steps look for their lines, because those of the older file are not the same ones.
        let mut is_all_there = true;
        for step in self.take_unsaved() {
            // The new file can have another picture for the same letter.
            if brings_objects(&step) {
                is_all_there = false;
                continue;
            }
            is_all_there &= self.edit(&Actor::System, &[step], None).is_ok();
        }
        is_all_there
    }

    fn begin_saving(
        &mut self,
    ) -> Option<(u64, impl FnOnce() -> Result<Vec<u8>, OsError> + Send + use<>)> {
        let version = self.version;
        let is_refused = |it: &Original| it.refused.as_ref().is_some_and(|(at, _)| *at == version);
        let is_possible = |it: &Original| it.saving.is_none() && !is_refused(it);
        if self.is_saved()
            || self.is_reading
            || !self.problem.is_empty()
            || !self.original.as_ref().is_some_and(is_possible)
        {
            return None;
        }
        let steps = self.take_unsaved();
        let lines = self.lines();
        let work = self.original.as_ref()?.write(lines);
        self.original.as_mut()?.saving = Some((version, steps));
        Some((version, work))
    }

    /// The steps are not saved after all.
    fn stop_saving(&mut self) {
        let saving = self.original.as_mut().and_then(|original| original.saving.take());
        saving.into_iter().for_each(|(_, steps)| self.are_unsaved(steps));
    }

    fn file_is_written(&mut self, stamp: Option<Stamp>) {
        self.stamp = stamp;
        if let Some(original) = &mut self.original {
            (original.saving, original.refused) = (None, None);
        }
    }

    fn refuse(&mut self, version: u64, reason: String) {
        self.stop_saving();
        if let Some(original) = &mut self.original {
            original.refused = Some((version, reason));
        }
    }
}

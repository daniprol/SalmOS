//! Marks what an agent did, see [`os_core::WindowMarks`]. It works the same in every app, and no app knows about it.
//!
//! **Before and after.** When a message of an agent comes to a window, the OS looks at the window first. When the agent
//! is done, or as soon as somebody else changes something there, it looks again and compares. For files it does the same
//! with their lines. So nothing depends on what a model says about its work, and nothing that the person did gets a mark.
//!
//! **Found again each time.** A mark remembers what it is about, such as the row `Call Ana`, and is found again in the
//! window as it is now. What isn't there any more has no mark: after Undo, on another page, or behind a filter.
//!
//! - [`things`]: what a person can read in a view.
//! - [`comparing`]: what is different in a view, and [`lines`] in a file. [`pieces`] has the words in one line.
//! - [`windows`]: looks at windows before and after, and [`files`] at files.
//! - [`placing`]: where the marks are now.
//! - [`doubting`]: which ones the person should look at, and what others say about a place.
//! - [`putting_back`]: takes back a single one, and [`reversing`] finds out how in the model of an app.

mod comparing;
mod doubting;
mod files;
mod lines;
mod model;
mod pieces;
mod placing;
mod putting_back;
mod reversing;
#[cfg(test)]
mod tests;
mod things;
mod windows;

use std::collections::BTreeMap;

use os_core::{MarkKind, MarkSource, Message, OsError, Remark};

use crate::runtime::Runtime;
use comparing::Difference;
use files::OpenFile;
use lines::LineDifference;
use reversing::ModelChange;
use windows::OpenWork;

/// All marks, and what agents work on now. Never stored.
#[derive(Default)]
pub(crate) struct Marking {
    last_id: u64,
    /// By window.
    open: BTreeMap<String, OpenWork>,
    /// Windows whose app may read a file that an agent changes.
    readers: BTreeMap<String, OpenWork>,
    /// By path.
    open_files: BTreeMap<String, OpenFile>,
    in_windows: BTreeMap<String, Vec<WindowMark>>,
    in_files: BTreeMap<String, Vec<FileMark>>,
    /// What was said about places that have no mark yet.
    remarks: Vec<Said>,
}

struct Said {
    run: String,
    window: String,
    remark: Remark,
}

/// What every mark has.
#[derive(Debug, Clone, Default)]
struct About {
    id: u64,
    run: String,
    doubt: Option<String>,
    source: Option<MarkSource>,
}

struct WindowMark {
    about: About,
    difference: Difference,
    /// How often the view had what is gone, when it was gone. Once more, and it is back.
    left: usize,
    /// What in the model of the app puts it back.
    change: Option<ModelChange>,
}

struct FileMark {
    /// The window whose app wrote the file, or empty.
    window: String,
    about: About,
    difference: LineDifference,
}

impl About {
    /// It goes away by itself.
    fn is_quiet(&self) -> bool {
        self.doubt.is_none()
    }
}

impl Marking {
    fn about(&mut self, run: &str) -> About {
        self.last_id += 1;
        About { id: self.last_id, run: run.into(), ..About::default() }
    }
}

impl Runtime {
    /// The work of a run is over.
    pub(crate) fn mark_work_of(&mut self, run: &str) {
        // Files come first, because a mark in a window can be about the same as one there.
        let files = self.marking.open_files.iter().filter(|(_, it)| it.run == run);
        for path in files.map(|(path, _)| path.clone()).collect::<Vec<_>>() {
            self.mark_file_work(&path, None);
        }
        let windows = self.marking.open.iter().filter(|(_, it)| it.run == run);
        for window in windows.map(|(id, _)| id.clone()).collect::<Vec<_>>() {
            self.mark_window_work(&window);
        }
        self.mark_readers(run);
        self.take_unsure(run);
        self.use_remarks(run);
        self.version += 1;
    }

    /// `os.is_right`: the person has looked at a mark, or at all marks of the window.
    pub(crate) fn accept_marks(&mut self, message: &Message) -> Result<(), OsError> {
        let ids: Vec<u64> = match id_in(message) {
            Some(id) => vec![id],
            None => self.marks_in(&message.window_id).marks.iter().map(|mark| mark.id).collect(),
        };
        self.forget_marks(|about| ids.contains(&about.id));
        self.version += 1;
        Ok(())
    }

    /// The work of a run is taken back. What it changed isn't found any more, but a note can be about a place that it
    /// never changed, such as a row for which it had no answer.
    pub(crate) fn forget_notes_of(&mut self, run: &str) {
        let is_note = |about: &About, kind: &MarkKind| {
            about.run == run && matches!(kind, MarkKind::Note { .. })
        };
        let Marking { in_windows, in_files, .. } = &mut self.marking;
        for marks in in_windows.values_mut() {
            marks.retain(|it| !is_note(&it.about, &it.difference.kind));
        }
        for marks in in_files.values_mut() {
            marks.retain(|it| !is_note(&it.about, &it.difference.kind));
        }
        self.version += 1;
    }

    fn forget_marks(&mut self, is_over: impl Fn(&About) -> bool) {
        let Marking { in_windows, in_files, .. } = &mut self.marking;
        in_windows.values_mut().for_each(|marks| marks.retain(|it| !is_over(&it.about)));
        in_files.values_mut().for_each(|marks| marks.retain(|it| !is_over(&it.about)));
        in_windows.retain(|_, marks| !marks.is_empty());
        in_files.retain(|_, marks| !marks.is_empty());
    }
}

/// Which mark a message is about.
fn id_in(message: &Message) -> Option<u64> {
    let id = message.payload["id"].as_u64();
    id.or_else(|| message.text("arg")?.parse().ok())
}

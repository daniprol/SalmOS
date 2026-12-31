//! What a run knows of the files and of the code of windows, so that it never overwrites what somebody
//! else changed in the meantime.
//!
//! Nothing is locked and nobody waits. A run remembers a hash of each file that it read or wrote, and
//! of the code of each window. [`Runtime::check_seen`] compares them with what is there now, before a
//! write, a delete or a patch. When somebody else was faster, only this call fails, and the model
//! reads why and looks again. The history tells who it was, and which changes are the run's own, such
//! as those of its shell commands. The data in a window doesn't count: it changes with every key.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use os_core::agent::FsOp;
use os_core::{Actor, AppState, Change, ChangeKind, JournalStep, ToolCall, ToolResult};

use super::calls::SKIPPED;
use crate::desktop::BAR_ID;
use crate::documents::plain;
use crate::documents::tracing::before;
use crate::runtime::Runtime;

const UNKNOWN: &str = "somebody else";

/// The versions that a run saw last, or made itself.
#[derive(Default)]
pub(super) struct SeenByRun(HashMap<Target, u64>);

#[derive(Clone, PartialEq, Eq, Hash)]
enum Target {
    /// Where the file really is, so that a link is the same file.
    File(String),
    /// The code of a window, by its id.
    Window(String),
}

impl SeenByRun {
    /// The known files at this path, and in it if it is a folder.
    fn files_in(&self, path: &str) -> Vec<Target> {
        let is_in = |it: &&Target| matches!(it, Target::File(file) if is_in(file, path));
        self.0.keys().filter(is_in).cloned().collect()
    }
}

impl Runtime {
    /// Fails when somebody else changed what a call is about since the run looked at it. What the run
    /// never looked at is no problem: the permission gate decides about that.
    pub(super) fn check_seen(&self, id: &str, call: &ToolCall) -> Result<(), String> {
        let Some(task) = self.harness.tasks.iter().find(|task| task.id == id) else {
            return Ok(());
        };
        let targets = match call {
            // An edit says which text it is about, so it can only fail when that has changed.
            ToolCall::FsOps { op: FsOp::Write, path, .. } => {
                vec![Target::File(self.place(path))]
            }
            ToolCall::FsOps { op: FsOp::Delete, path, .. } => task.seen.files_in(&self.place(path)),
            // The tool itself says it when there is no such window.
            ToolCall::PatchWindow { window_id, new_window: false, .. }
                if self.app(window_id).is_some() =>
            {
                vec![Target::Window(window_id.clone())]
            }
            _ => Vec::new(),
        };
        for target in targets {
            let now = self.version_of(&target);
            if task.seen.0.get(&target).is_none_or(|seen| *seen == now) {
                continue;
            }
            let Some(who) = self.who_changed(id, &target) else { continue };
            return Err(match target {
                Target::File(path) => {
                    let what = if now == no_file() { "removed" } else { "changed" };
                    format!(
                        "`{path}` was {what} by {who} since you last saw it. Read it again with \
                         `fs_ops`, then decide"
                    )
                }
                Target::Window(id) => format!(
                    "the code of `{id}` was changed by {who} since you last saw it. Look at it \
                     again with `inspect_ui`, then decide"
                ),
            });
        }
        Ok(())
    }

    /// Remembers the code of the windows that a run did not know yet. For most of them that is when
    /// it begins, and for the others when they opened.
    pub(super) fn note_windows(&mut self, id: &str) {
        let windows = self.windows.iter().map(|window| window.id.as_str()).chain([BAR_ID]);
        let windows: Vec<_> = windows.map(|window| Target::Window(window.into())).collect();
        for target in windows {
            let is_new = |task: &mut super::Task| !task.seen.0.contains_key(&target);
            if self.harness.task(id).is_some_and(is_new) {
                let now = self.version_of(&target);
                self.note(id, target, now);
            }
        }
    }

    /// Remembers what a run saw or changed with a call.
    pub(super) fn note_seen(&mut self, step: &JournalStep, result: &ToolResult) {
        if result.output == SKIPPED {
            return;
        }
        let id = &step.task_id;
        match &step.call {
            ToolCall::FsOps { op: FsOp::Read, path, lines, .. } => {
                if result.ok {
                    self.note_rows(id, &plain(path));
                }
                let text = result.output["content"].as_str().filter(|_| result.ok);
                // Those words are not what is in the file.
                let has_own_text = !self.has_format(path) && !self.has_words_of_paper(path);
                let text = text.filter(|_| has_own_text);
                let target = Target::File(self.place(path));
                // A part says nothing about the rest, so what the run knew of the whole file still counts.
                if lines.is_some() {
                    return;
                }
                if text.is_some() {
                    self.note(id, target, file_version(text));
                } else if self.workspace.read(path).is_err() {
                    // Now the run knows that there is no text. After a no of the person it knows nothing.
                    let now = self.version_of(&target);
                    self.note(id, target, now);
                }
            }
            ToolCall::FsOps { op: FsOp::Write, path, content, .. } if result.ok => {
                self.forget_rows(id, &plain(path));
                self.note(id, Target::File(self.place(path)), file_version(Some(content)));
            }
            ToolCall::FsOps { op: FsOp::Edit, path, .. } if result.ok => {
                let target = Target::File(self.place(path));
                if self.knew_before_edit(id, path, &target) {
                    let now = self.version_of(&target);
                    self.note(id, target, now);
                }
            }
            ToolCall::FsOps { op: FsOp::Delete, path, .. } if result.ok => {
                let path = self.place(path);
                let mut gone = vec![Target::File(path.clone())];
                gone.extend(self.harness.task(id).map_or(Vec::new(), |it| it.seen.files_in(&path)));
                for target in gone {
                    self.note(id, target, no_file());
                }
            }
            ToolCall::RunCommand { .. } => {
                self.forget_rows_after_command(id);
                if self.has_unknown_changes(id) {
                    self.note_all_files(id);
                }
            }
            ToolCall::InspectUi { window_id: Some(window_id), .. }
            | ToolCall::PatchWindow { window_id, .. }
                if result.ok =>
            {
                // A new window can have another id than the one that the call wanted.
                let window = result.output["opened"].as_str().unwrap_or(window_id);
                let target = Target::Window(window.into());
                let now = self.version_of(&target);
                self.note(id, target, now);
            }
            _ => {}
        }
    }

    fn note(&mut self, id: &str, target: Target, version: u64) {
        if let Some(task) = self.harness.task(id) {
            task.seen.0.insert(target, version);
        }
    }

    /// Whether a run knew the whole file before its last edit. An edit works without that, but then the run
    /// must not overwrite all of it.
    fn knew_before_edit(&self, id: &str, path: &str, target: &Target) -> bool {
        let mut changes = self.history.part(0..self.history.position()).iter().rev();
        let latest = changes.find(|change| change.run.as_deref() == Some(id));
        let Some(ChangeKind::Edited { path: edited, steps, .. }) = latest.map(|it| &it.kind) else {
            // On a copy, where nobody else works.
            return true;
        };
        let task = self.harness.tasks.iter().find(|task| task.id == id);
        let seen = task.and_then(|task| task.seen.0.get(target));
        let text = self.workspace.read(path).ok().filter(|_| edited == path);
        let was = text.and_then(|text| before(&text, steps));
        seen.is_some() && seen == was.map(|text| file_version(Some(&text))).as_ref()
    }

    /// Whether the latest change of a run is a command of which the history can't tell what it changed,
    /// because there was no way to make copies.
    fn has_unknown_changes(&self, id: &str) -> bool {
        let mut changes = self.history.part(0..self.history.position()).iter().rev();
        let latest = changes.find(|change| change.run.as_deref() == Some(id));
        latest.is_some_and(|change| {
            matches!(&change.kind, ChangeKind::FilesChanged { files, .. } if files.is_empty())
        })
    }

    /// Takes all files as they are now, except for those that somebody else is known to have changed.
    fn note_all_files(&mut self, id: &str) {
        let files = self.harness.task(id).map_or(Vec::new(), |task| task.seen.files_in(""));
        for target in files {
            if self.who_changed(id, &target).is_none_or(|who| who == UNKNOWN) {
                let now = self.version_of(&target);
                self.note(id, target, now);
            }
        }
    }

    /// Who made something as it is now. `None` when it was the run itself.
    fn who_changed(&self, id: &str, target: &Target) -> Option<&'static str> {
        let (now, position) = (self.version_of(target), self.history.position());
        let is_own_edit = |change: &Change| {
            change.run.as_deref() == Some(id) && matches!(change.kind, ChangeKind::Edited { .. })
        };
        let led_to_now = |change: &&Change| {
            !is_own_edit(change) && self.version_in(change, target, true) == Some(now)
        };
        let is_undone = |change: &Change| self.version_in(change, target, false) == Some(now);
        // Only a person can go back.
        if self.history.part(position..self.history.infos().len()).iter().any(is_undone) {
            return Some("the person");
        }
        let Some(change) = self.history.part(0..position).iter().rev().find(led_to_now) else {
            return Some(UNKNOWN);
        };
        match (&change.run, &change.actor) {
            (Some(run), _) if run == id => None,
            (Some(_), _) | (None, Actor::Agent(_)) => Some("another agent"),
            (None, Actor::Human | Actor::Device(_)) => Some("the person"),
            _ => Some(UNKNOWN),
        }
    }

    /// The version that something had after a change, or before it. `None` when the change is about
    /// something else, or nobody knows.
    fn version_in(&self, change: &Change, target: &Target, after: bool) -> Option<u64> {
        match target {
            Target::File(path) => self.file_in(&change.kind, path, after),
            Target::Window(id) => match &change.kind {
                ChangeKind::App { before, after: end }
                    if change.window_id == *id && before.patches != end.patches =>
                {
                    let source = self.windows.get(id).and_then(|window| window.source.as_ref());
                    Some(code_version(source, if after { end } else { before }))
                }
                ChangeKind::WindowOpened { window, .. } if after && window.id == *id => {
                    Some(code_version(window.source.as_ref(), &window.state))
                }
                _ => None,
            },
        }
    }

    fn file_in(&self, kind: &ChangeKind, file: &str, after: bool) -> Option<u64> {
        // Nobody kept the text of a file that moved, so what is there now counts.
        let moved = |is_here: bool| {
            if is_here {
                self.workspace.exists(file).then(|| self.version_of(&Target::File(file.into())))
            } else {
                Some(no_file())
            }
        };
        match kind {
            ChangeKind::FileWritten { path, before, after: end, .. }
                if self.place(path) == file =>
            {
                Some(file_version(if after { Some(end) } else { before.as_deref() }))
            }
            // It only knows some lines, so the file as it is now counts. When the run did it itself and knew the
            // whole file, that was noted then.
            ChangeKind::Edited { path, .. } if after && self.place(path) == file => moved(true),
            ChangeKind::FileTrashed { path, .. } | ChangeKind::FileRenamed { path, .. }
                if is_in(file, &self.place(path)) =>
            {
                moved(!after)
            }
            ChangeKind::FileRenamed { new_path: path, .. } | ChangeKind::PathMade { path, .. }
                if is_in(file, &self.place(path)) =>
            {
                moved(after)
            }
            ChangeKind::FilesChanged { files, .. } => {
                let swap = files.iter().find(|it| it.path == file)?;
                let Some(version) = (if after { &swap.after } else { &swap.before }) else {
                    return Some(no_file());
                };
                let text = self.workspace.text_of(file, Some(version))?;
                Some(file_version(Some(&text)))
            }
            _ => None,
        }
    }

    fn version_of(&self, target: &Target) -> u64 {
        match target {
            Target::Window(id) => hash(&self.agent_code(id)),
            Target::File(path) if !self.workspace.exists(path) => no_file(),
            // Something that is no text any more is not what the run saw.
            Target::File(path) => {
                self.workspace.read(path).map_or(0, |text| file_version(Some(&text)))
            }
        }
    }

    /// The one name of a file that has several, because of links.
    fn place(&self, path: &str) -> String {
        self.workspace.real(path).unwrap_or_else(|| path.into())
    }
}

/// Whether `file` is `path`, or in this folder.
fn is_in(file: &str, path: &str) -> bool {
    Path::new(file).starts_with(path)
}

fn file_version(text: Option<&str>) -> u64 {
    hash(&text)
}

/// The same as the hash of [`Runtime::agent_code`].
fn code_version(source: Option<&String>, state: &AppState) -> u64 {
    hash(&source.into_iter().chain(&state.patches).collect::<Vec<_>>())
}

fn no_file() -> u64 {
    file_version(None)
}

fn hash(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

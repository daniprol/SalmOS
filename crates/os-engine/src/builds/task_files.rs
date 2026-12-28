//! Which files a finished task needed, and which ones it wrote. The first are the practice files of the
//! app, as they were before the task. The second are what the app has to write as well.

use std::collections::BTreeMap;

use os_core::agent::FsOp;
use os_core::{ChangeKind, Command, JournalStep, ToolCall};

use super::code::{Files, SAMPLES, WROTE};
use super::paths::check_path;
use crate::documents::tracing::before;
use crate::harness::is_cut;
use crate::history::revert::deeds;
use crate::runtime::Runtime;

/// How many files are copied, and how large each may be, in bytes.
const MAX_COPIES: usize = 40;
const MAX_COPY: usize = 80 * 1024;

/// Texts by their paths in the workspace.
#[derive(Default)]
pub(super) struct TaskFiles {
    pub samples: Files,
    pub wrote: Files,
    /// Private, too large, or too many.
    pub left_out: Vec<String>,
}

/// A path, and its text before and after a change. `None` when there was no file, or no text.
type Version = (String, Option<String>, Option<String>);

impl TaskFiles {
    /// The same files where a build has them.
    pub fn in_build(&self) -> Files {
        let place = |folder: &'static str| {
            move |(path, text): (&String, &String)| (format!("{folder}{path}"), text.clone())
        };
        let wrote = self.wrote.iter().map(place(WROTE));
        self.samples.iter().map(place(SAMPLES)).chain(wrote).collect()
    }
}

impl Runtime {
    pub(super) fn files_of_task(&self, run: &str, steps: &[JournalStep]) -> TaskFiles {
        let changed = self.changed_by_task(run);
        let mut kept = TaskFiles::default();
        for (path, text) in self.read_by_task(steps) {
            if !changed.contains_key(&path) {
                self.keep(&mut kept, path, Some(text), None);
            }
        }
        for (path, (before, after)) in changed {
            self.keep(&mut kept, path, before, after);
        }
        kept
    }

    pub(super) fn is_private_file(&self, path: &str) -> bool {
        self.workspace.reach(&Command::ReadFile { path: path.into(), lines: None }).is_private
    }

    fn keep(
        &self,
        kept: &mut TaskFiles,
        path: String,
        before: Option<String>,
        after: Option<String>,
    ) {
        if before.is_none() && after.is_none() {
            return;
        }
        let is_small = |text: &Option<String>| text.as_ref().is_none_or(|it| it.len() <= MAX_COPY);
        let has_room = kept.samples.len() + kept.wrote.len() < MAX_COPIES;
        let has_place = check_path(&format!("{SAMPLES}{path}")).is_ok();
        if !has_room
            || !has_place
            || !is_small(&before)
            || !is_small(&after)
            || self.is_private_file(&path)
        {
            kept.left_out.push(path);
            return;
        }
        kept.samples.extend(before.map(|text| (path.clone(), text)));
        kept.wrote.extend(after.map(|text| (path, text)));
    }

    /// Each file that the task changed, with its text before the first change and after the last one.
    fn changed_by_task(&self, run: &str) -> BTreeMap<String, (Option<String>, Option<String>)> {
        let family = self.harness.family(run);
        let changes = self.history.part(0..self.history.position());
        let mut own: Vec<_> = deeds(changes, &family).collect();
        own.reverse();
        let mut changed = BTreeMap::new();
        for deed in own {
            // The file that is there now is not what the task wrote when somebody changed it since.
            let is_as_it_was = deed.obstacle.is_none();
            for (path, before, after) in self.versions(&deed.change.kind, is_as_it_was) {
                changed.entry(path).or_insert((before, None)).1 = after;
            }
        }
        changed
    }

    fn versions(&self, change: &ChangeKind, is_as_it_was: bool) -> Vec<Version> {
        let old = |path: &str| self.workspace.text_at(path).ok().flatten();
        let now = |path: &str| old(path).filter(|_| is_as_it_was);
        match change {
            ChangeKind::FileWritten { path, before, after, .. } => {
                vec![(path.clone(), before.clone(), Some(after.clone()))]
            }
            ChangeKind::Edited { path, steps, .. } => {
                let after = now(path);
                vec![(path.clone(), after.as_deref().and_then(|it| before(it, steps)), after)]
            }
            ChangeKind::FileTrashed { path, trash_path } => {
                vec![(path.clone(), old(trash_path), None)]
            }
            ChangeKind::FileRenamed { path, new_path } => {
                let text = now(new_path);
                vec![(path.clone(), text.clone(), None), (new_path.clone(), None, text)]
            }
            ChangeKind::PathMade { path, .. } => vec![(path.clone(), None, now(path))],
            ChangeKind::FilesChanged { files, .. } => {
                let version = |file: &os_core::FileSwap| {
                    let before = file.before.as_ref().and_then(|before| old(&before.kept));
                    let after = file.after.as_ref().and_then(|_| now(&file.path));
                    (file.path.clone(), before, after)
                };
                files.iter().map(version).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The files that the agent read, also those that it named in a command.
    fn read_by_task(&self, steps: &[JournalStep]) -> Files {
        let mut read = Files::new();
        for step in steps {
            let Some(result) = step.result.as_ref().filter(|result| result.ok) else { continue };
            match &step.call {
                ToolCall::FsOps { op: FsOp::Read, path, .. } => {
                    let path = self.workspace.from_root(path);
                    // It may be different now, but the end of a long text is only in the file.
                    let seen = result.output["content"].as_str().filter(|text| !is_cut(text));
                    let text = seen.map(String::from).or_else(|| self.workspace.read(path).ok());
                    read.extend(text.map(|text| (path.into(), text)));
                }
                ToolCall::RunCommand { command, .. } => {
                    for path in self.named_in(command) {
                        let text = self.workspace.read(&path).ok();
                        read.extend(text.map(|text| (path, text)));
                    }
                }
                _ => {}
            }
        }
        read
    }

    /// The files whose paths are in a command, also as `invoices/*.csv`.
    fn named_in(&self, command: &str) -> Vec<String> {
        let ends_word = |it: char| it.is_whitespace() || "'\"`<>|;&()=,".contains(it);
        let words = command.split(ends_word).filter(|word| !word.is_empty());
        let paths = words.flat_map(|word| {
            let path = self.workspace.from_root(word);
            let path = path.strip_prefix("./").unwrap_or(path);
            let (folder, name) = path.rsplit_once('/').unwrap_or((".", path));
            let Some((start, end)) = name.split_once('*') else { return vec![path.to_string()] };
            let listed = self.workspace.list(folder).unwrap_or_default();
            let names = listed["entries"].as_array().into_iter().flatten();
            let names = names.filter_map(|entry| entry["name"].as_str());
            let fits = |name: &&str| {
                name.len() >= start.len() + end.len()
                    && name.starts_with(start)
                    && name.ends_with(end)
            };
            let full = |name: &str| match folder {
                "." => name.to_string(),
                folder => format!("{folder}/{name}"),
            };
            names.filter(fits).map(full).collect()
        });
        paths.filter(|path| self.workspace.exists(path)).collect()
    }
}

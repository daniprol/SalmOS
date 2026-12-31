//! All branches: the open ones, and those that the person decided about in the last days. Each is a
//! folder with a `branch.json`, so they are still there after a restart.

use std::fs;
use std::path::{Path, PathBuf};

use os_core::{Branch, BranchChanges, BranchState, OsError, Source, tr};

use super::folder::{self, failed};
use super::settling::is_settled;
use crate::effects::Workspace;
use crate::origin::add_all;

const ABOUT: &str = "branch.json";
/// How long the person can bring back what they discarded.
const KEPT_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// How many decided ones stay, because each can be as large as the workspace.
const MAX_DECIDED: usize = 6;

pub(crate) struct Branches {
    /// The folder with all of them. It is there only after the first copy.
    place: PathBuf,
    /// Oldest first.
    entries: Vec<Entry>,
}

pub(crate) struct Entry {
    pub branch: Branch,
    /// The copy. `None` while it is being made.
    pub workspace: Option<Workspace>,
    /// What changed, for an agent that compares several attempts.
    pub brief: String,
    /// A program of others works on it, or did when SalmOS ended.
    pub is_with_program: bool,
}

impl Branches {
    /// Finds the branches of the last session. What has no files any more is gone.
    pub fn open(workspace: &Workspace) -> Branches {
        let place = folder::place(workspace);
        let mut entries: Vec<Entry> = fs::read_dir(&place)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|it| {
                let entry = load(&it.path());
                if entry.is_none() {
                    let _ = fs::remove_dir_all(it.path());
                }
                entry
            })
            .collect();
        entries.sort_by(|a, b| a.branch.id.cmp(&b.branch.id));
        Branches { place, entries }
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter()
    }

    /// For people, oldest first.
    pub fn all(&self) -> Vec<Branch> {
        self.entries.iter().map(|it| it.branch.clone()).collect()
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|it| it.branch.id == id)
    }

    pub fn folder(&self, id: &str) -> PathBuf {
        self.place.join(id)
    }

    /// Fails while a program could put a link in the way of SalmOS, which would open the wrong file with all rights of the
    /// person. A program of others does as it likes while SalmOS works, and our own agent waits.
    pub fn out_of_reach(&self, id: &str) -> Result<(), OsError> {
        let Some(entry) = self.get(id) else { return Ok(()) };
        let is_working = entry.branch.state == BranchState::Working;
        let why = match () {
            () if is_working && entry.is_with_program => tr("an agent still works on this copy"),
            () if !is_working && !is_settled(&self.folder(id)) => tr(
                "SalmOS could not read all files of this copy yet. Ask the agent once more, or discard the copy",
            ),
            () => return Ok(()),
        };
        Err(OsError::File(why.into()))
    }

    /// Adds one that has no files yet, and returns its id. The ids are in the order of their time.
    pub fn add(&mut self, mut branch: Branch) -> String {
        let mut number = branch.at_ms;
        while self.get(&format!("copy-{number}")).is_some() {
            number += 1;
        }
        branch.id = format!("copy-{number}");
        let id = branch.id.clone();
        self.entries.push(Entry {
            branch,
            workspace: None,
            brief: String::new(),
            is_with_program: false,
        });
        id
    }

    pub fn change(&mut self, id: &str, change: impl FnOnce(&mut Entry)) -> Result<(), OsError> {
        let Some(entry) = self.entries.iter_mut().find(|it| it.branch.id == id) else {
            return Ok(());
        };
        change(entry);
        // Before that there is no folder.
        match entry.workspace {
            Some(_) => {
                let about = serde_json::to_vec(&entry.branch)?;
                fs::write(self.place.join(id).join(ABOUT), about).map_err(failed)
            }
            None => Ok(()),
        }
    }

    /// An agent begins to work on it, or ends.
    pub fn set_state(&mut self, id: &str, state: BranchState) -> Result<(), OsError> {
        self.change(id, |it| it.branch.state = state)
    }

    pub fn learn(&mut self, id: &str, sources: Vec<Source>) -> Result<(), OsError> {
        self.change(id, |it| {
            add_all(&mut it.branch.foreign, sources);
        })
    }

    /// The next request there begins with the person's files. A new window can have the id of an old one.
    pub fn leave_conversation(&mut self, conversation: &str) -> Result<(), OsError> {
        let ids = self.entries.iter().filter(|it| it.branch.conversation == conversation);
        let ids: Vec<String> = ids.map(|it| it.branch.id.clone()).collect();
        ids.iter().try_for_each(|id| self.change(id, |it| it.branch.conversation.clear()))
    }

    /// Takes in how much is different now.
    pub fn compared(&mut self, id: &str, changed: BranchChanges) -> Result<(), OsError> {
        self.change(id, |it| it.branch.changed = changed)
    }

    /// Forgets one. Returns its folder, which somebody has to delete.
    pub fn remove(&mut self, id: &str) -> PathBuf {
        self.entries.retain(|it| it.branch.id != id);
        self.folder(id)
    }

    /// Forgets the decided ones that are too old or too many, and returns their folders.
    pub fn remove_old(&mut self, now: u64) -> Vec<PathBuf> {
        let decided = self.entries.iter().rev().filter_map(|it| Some((it, it.branch.decided_ms?)));
        let is_old = |(index, (_, at)): &(usize, (&Entry, u64))| {
            *index >= MAX_DECIDED || at.saturating_add(KEPT_MS) < now
        };
        let old = decided.enumerate().filter(is_old).map(|(_, (it, _))| it.branch.id.clone());
        let old: Vec<String> = old.collect();
        old.iter().map(|id| self.remove(id)).collect()
    }
}

fn load(folder: &Path) -> Option<Entry> {
    let branch: Branch = serde_json::from_slice(&fs::read(folder.join(ABOUT)).ok()?).ok()?;
    let is_itself = folder.file_name().is_some_and(|name| *name == *branch.id);
    let workspace = folder::open(folder).ok().filter(|_| is_itself)?;
    let is_with_program = branch.state == BranchState::Working;
    Some(Entry { branch, workspace: Some(workspace), brief: String::new(), is_with_program })
}

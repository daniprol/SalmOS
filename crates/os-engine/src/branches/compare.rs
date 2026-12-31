//! What is different between a copy and the person's files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use os_core::{BranchChange, BranchChanges, BranchFile, DiffKind, OsError, tr};

use super::folder::{self, Base, file_at};
use crate::compare;
use crate::effects::copies::{Look, number_of};
use crate::effects::{Workspace, is_present};
use crate::origin::PACKAGES;

/// Nobody looks at more files than this one by one.
const MAX_FILES: usize = 500;
/// After this many lines, the other files only have their numbers.
const MAX_LINES: usize = 5000;

/// One file, or a folder without any files, that the agent changed in the copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub path: String,
    pub change: BranchChange,
    pub was: Option<String>,
    pub is_folder: bool,
    pub is_conflict: bool,
}

/// The copy, compared with the workspace as it is now.
pub struct Comparison {
    pub copy: Workspace,
    pub differences: Vec<Difference>,
    /// Folders that the copy has no more.
    pub gone_folders: Vec<String>,
}

impl Comparison {
    /// This can take a while.
    pub fn new(workspace: &Workspace, folder: &Path) -> Result<Comparison, OsError> {
        let base = Base::load(folder)?;
        let copy = folder::open(folder)?;
        let look = Look::at(copy.root())
            .ok_or_else(|| OsError::File(tr("the copy has too many files by now").into()))?;
        let paths: BTreeSet<&String> = base.files.keys().chain(look.files.keys()).collect();
        // A link that the agent made is not kept, and it does not mean that something was deleted.
        let is_hidden = |path: &str| {
            base.is_left_out(path)
                || folder::is_built(&look, path)
                || Path::new(path).ancestors().any(|it| look.links.contains(&*it.to_string_lossy()))
        };
        let files = paths.into_iter().filter(|path| !is_hidden(path));
        let files = files.filter_map(|path| difference(path, &base, &copy, workspace));
        let mut differences = with_renames(files.collect(), &copy, workspace);

        let is_empty = |folder: &str, files: &BTreeSet<&String>| {
            let start = format!("{folder}/");
            files.range(start.clone()..).next().is_none_or(|path| !path.starts_with(&start))
        };
        let now: BTreeSet<&String> = look.files.keys().chain(&look.folders).collect();
        let before: BTreeSet<&String> = base.files.keys().chain(&base.folders).collect();
        let made = look.folders.difference(&base.folders).filter(|it| is_empty(it, &now));
        let made = made.filter(|it| !is_present(&workspace.root().join(it)));
        let gone_folders: Vec<String> = base.folders.difference(&look.folders).cloned().collect();
        let is_there = |it: &&String| workspace.root().join(it).is_dir();
        let gone = gone_folders.iter().filter(|it| is_empty(it, &before)).filter(is_there);
        let made = made.map(|it| (it, BranchChange::Added));
        let folders = made.chain(gone.map(|it| (it, BranchChange::Removed)));
        differences.extend(folders.filter(|(path, _)| !is_hidden(path)).map(|(path, change)| {
            let path = path.clone();
            Difference { path, change, was: None, is_folder: true, is_conflict: false }
        }));
        Ok(Comparison { copy, differences, gone_folders })
    }

    /// For the person: what needs a decision comes first, and folders that nobody reads come last. Also
    /// tells how many more there are.
    pub fn files(&self, workspace: &Workspace) -> (Vec<BranchFile>, usize) {
        let mut folded: BTreeMap<&str, Vec<&Difference>> = BTreeMap::new();
        for it in &self.differences {
            folded.entry(folded_path(&it.path)).or_default().push(it);
        }
        let mut rows: Vec<_> = folded.into_iter().collect();
        rows.sort_by_key(|(path, all)| {
            (!all.iter().any(|it| it.is_conflict), *path != all[0].path)
        });
        let more = rows.len().saturating_sub(MAX_FILES);
        let mut room = MAX_LINES;
        let files = rows.iter().take(MAX_FILES).map(|(path, all)| match all[..] {
            [it] if it.path == **path => self.file(it, workspace, &mut room),
            _ => folder_row(path, all),
        });
        (files.collect(), more)
    }

    pub fn changes(&self, files: &[BranchFile]) -> BranchChanges {
        let count = |change| self.differences.iter().filter(|it| it.change == change).count();
        BranchChanges {
            changed: count(BranchChange::Changed),
            added: count(BranchChange::Added),
            removed: count(BranchChange::Removed),
            conflicts: self.differences.iter().filter(|it| it.is_conflict).count(),
            lines_added: files.iter().map(|file| file.lines_added).sum(),
            lines_removed: files.iter().map(|file| file.lines_removed).sum(),
        }
    }

    fn file(&self, it: &Difference, workspace: &Workspace, room: &mut usize) -> BranchFile {
        let before = workspace.text_at(it.was.as_ref().unwrap_or(&it.path));
        let after = self.copy.text_at(&it.path);
        let mut lines = match (before, after) {
            _ if it.is_folder => Vec::new(),
            (Ok(before), Ok(after)) => {
                compare::compare(&before.unwrap_or_default(), &after.unwrap_or_default())
            }
            _ => Vec::new(),
        };
        let count = |kind| lines.iter().filter(|line| line.kind == kind).count();
        let (lines_added, lines_removed) = (count(DiffKind::Added), count(DiffKind::Removed));
        lines = compare::shorten(lines);
        if lines.len() > *room {
            let text = tr("There is too much to show it all here");
            lines = vec![compare::line(DiffKind::Skipped, text.into())];
        }
        *room -= lines.len().min(*room);
        BranchFile {
            path: it.path.clone(),
            change: it.change,
            was: it.was.clone(),
            files: usize::from(!it.is_folder),
            is_conflict: it.is_conflict,
            lines_added,
            lines_removed,
            lines,
        }
    }
}

fn folder_row(path: &str, all: &[&Difference]) -> BranchFile {
    let first = all[0].change;
    let is_one_kind = all.iter().all(|it| it.change == first);
    BranchFile {
        path: path.into(),
        change: if is_one_kind { first } else { BranchChange::Changed },
        was: None,
        files: all.iter().filter(|it| !it.is_folder).count(),
        is_conflict: all.iter().any(|it| it.is_conflict),
        lines_added: 0,
        lines_removed: 0,
        lines: Vec::new(),
    }
}

/// What git writes for itself with every commit.
const OF_GIT: [&str; 11] = [
    "objects",
    "refs",
    "logs",
    "modules",
    "worktrees",
    "index",
    "HEAD",
    "ORIG_HEAD",
    "FETCH_HEAD",
    "COMMIT_EDITMSG",
    "packed-refs",
];
/// What can make git run a program, or tells it to look for these elsewhere. A project in a project has them too, such as
/// in `.git/modules/lib/config`.
const STARTS_PROGRAMS: [&str; 5] = ["hooks", "config", "config.worktree", "commondir", "gitdir"];

/// `web/node_modules/left-pad/index.js` becomes `web/node_modules`. Most paths stay as they are, and so does what is
/// special in the folder of git.
fn folded_path(path: &str) -> &str {
    if let Some((_, inside)) = format!("/{path}").split_once("/.git/") {
        let is_usual = inside.split('/').next().is_some_and(|name| OF_GIT.contains(&name));
        // Some disks don't tell large letters from small ones.
        let starts = |name: &str| STARTS_PROGRAMS.contains(&&*name.to_lowercase());
        if !is_usual || inside.split('/').any(starts) {
            return path;
        }
    }
    let mut end = 0;
    for name in path.split('/') {
        end += name.len();
        if name == ".git" || PACKAGES.contains(&name) {
            return &path[..end];
        }
        end += 1;
    }
    path
}

/// `None` when the agent did not change it, or when the person has the same by now.
fn difference(
    path: &str,
    base: &Base,
    copy: &Workspace,
    workspace: &Workspace,
) -> Option<Difference> {
    let is_same_for_person = base.is_same(path, workspace);
    let full = workspace.root().join(path);
    // A file can also take the place of a folder.
    let is_free = !is_present(&full) || full.is_dir() && base.folders.contains(path);
    let (change, is_conflict) = match (base.files.contains_key(path), file_at(copy, path)) {
        (true, None) => (BranchChange::Removed, !is_same_for_person),
        (false, _) => (BranchChange::Added, !is_free),
        (true, Some(_)) if base.is_same(path, copy) => return None,
        (true, Some(_)) => (BranchChange::Changed, !is_same_for_person),
    };
    let is_done = match change {
        BranchChange::Removed => !is_present(&full),
        _ => has_same_content(path, copy, path, workspace),
    };
    let path = path.into();
    (!is_done).then_some(Difference { path, change, was: None, is_folder: false, is_conflict })
}

fn has_same_content(path: &str, copy: &Workspace, other: &str, workspace: &Workspace) -> bool {
    let size = |workspace, path| file_at(workspace, path).map(|details| details.len());
    let number = |workspace: &Workspace, path| number_of(&workspace.root().join(path));
    let known = size(copy, path);
    known.is_some()
        && known == size(workspace, other)
        && number(copy, path).is_some_and(|it| Some(it) == number(workspace, other))
}

/// A file that is gone and one that is new with the same content are one file with another path.
fn with_renames(
    files: Vec<Difference>,
    copy: &Workspace,
    workspace: &Workspace,
) -> Vec<Difference> {
    let is_free = |it: &&Difference| !it.is_conflict;
    let (gone, mut files): (Vec<_>, Vec<_>) =
        files.into_iter().partition(|it| it.change == BranchChange::Removed);
    let mut by_size: BTreeMap<u64, Vec<&Difference>> = BTreeMap::new();
    for it in gone.iter().filter(is_free) {
        let size = file_at(workspace, &it.path).map_or(0, |details| details.len());
        by_size.entry(size).or_default().push(it);
    }
    // Empty files are all the same.
    by_size.remove(&0);
    let mut moved = BTreeSet::new();
    let added = |it: &&mut Difference| it.change == BranchChange::Added && !it.is_conflict;
    for it in files.iter_mut().filter(added) {
        let Some(size) = file_at(copy, &it.path).map(|details| details.len()) else { continue };
        let Some(old) = by_size.get_mut(&size) else { continue };
        let is_it = |old: &&Difference| has_same_content(&it.path, copy, &old.path, workspace);
        if let Some(index) = old.iter().position(is_it) {
            let was = old.remove(index).path.clone();
            moved.insert(was.clone());
            (it.change, it.was) = (BranchChange::Changed, Some(was));
        }
    }
    files.extend(gone.into_iter().filter(|it| !moved.contains(&it.path)));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

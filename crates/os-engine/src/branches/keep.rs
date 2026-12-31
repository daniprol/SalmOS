//! Puts what an agent changed in a copy into the person's files, as one change that Undo can take back.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use os_core::{BranchChange, ChangeKind, FileSwap, OsError, tr, tr_with};

use super::compare::{Comparison, Difference};
use super::folder::{failed, file_at};
use crate::effects::copies::{Look, copy, free_folder, modified, version_of};
use crate::effects::{TRASH, Workspace, is_present, with_slashes};

/// How many names an error has.
const MAX_NAMES: usize = 5;

/// Keeps everything but what is in `leave`. What the person changed too has to be in `replace` or in
/// `leave`. Both also take folders. This can take a while, and returns how many files it kept.
pub fn keep(
    workspace: &Workspace,
    folder: &Path,
    leave: &[String],
    replace: &[String],
) -> Result<(ChangeKind, usize), OsError> {
    let comparison = Comparison::new(workspace, folder)?;
    let is_in = |path: &str, all: &[String]| all.iter().any(|it| Path::new(path).starts_with(it));
    let is_left = |it: &Difference| {
        is_in(&it.path, leave) || it.was.as_ref().is_some_and(|was| is_in(was, leave))
    };
    let kept: Vec<&Difference> = comparison.differences.iter().filter(|it| !is_left(it)).collect();
    let undecided = kept.iter().filter(|it| it.is_conflict && !is_in(&it.path, replace));
    let undecided: Vec<&str> = undecided.map(|it| &*it.path).take(MAX_NAMES).collect();
    if !undecided.is_empty() {
        return Err(OsError::File(tr_with(
            "you changed {files} too. Decide which version you want",
            &[("files", &undecided.join(", "))],
        )));
    }
    if kept.is_empty() {
        return Err(OsError::Invalid(tr("there is nothing left to keep").into()));
    }
    let place = free_folder(workspace.trash(), "kept").ok_or_else(|| {
        OsError::File(tr("there is no place for the files that Undo needs").into())
    })?;
    let change = take_over(workspace, &comparison, &kept, &place, |path| is_in(path, leave));
    match change.and_then(|change| swap(workspace, change)) {
        Ok(change) => Ok((change, kept.len())),
        Err(error) => {
            let place = workspace.trash().join(place);
            // Unless something of the person could not go back to its place.
            if Look::at(&place.join("before"))
                .is_none_or(|it| it.files.is_empty() && it.unreadable.is_empty())
            {
                let _ = fs::remove_dir_all(place);
            }
            Err(error)
        }
    }
}

/// Puts the new versions next to the workspace. Nothing of the person has changed after that.
fn take_over(
    workspace: &Workspace,
    comparison: &Comparison,
    kept: &[&Difference],
    place: &str,
    is_left: impl Fn(&str) -> bool,
) -> Result<ChangeKind, OsError> {
    let is_there = |path: &str| is_present(&workspace.root().join(path));
    let (mut files, mut made_folders) = (Vec::new(), BTreeSet::new());
    for it in kept.iter().filter(|it| !it.is_folder) {
        let gone = it.was.as_ref().or((it.change == BranchChange::Removed).then_some(&it.path));
        let new = (it.change != BranchChange::Removed).then_some(&it.path);
        for path in gone.into_iter().chain(new) {
            let before = file_at(workspace, path).map(|details| {
                let kept = format!("{TRASH}/{place}/before/{path}");
                version_of(&details, workspace.root(), path, kept)
            });
            if before.is_none() && is_there(path) && !comparison.gone_folders.contains(path) {
                let text = tr_with("`{path}` is not a file", &[("path", path)]);
                return Err(OsError::File(text));
            }
            let after = if Some(path) == new {
                Some(copy_out(workspace, &comparison.copy, path, place)?)
            } else {
                None
            };
            files.push(FileSwap { path: path.clone(), before, after });
        }
    }
    let gone_files: BTreeSet<&str> =
        files.iter().filter(|it| it.after.is_none()).map(|it| &*it.path).collect();
    let made = kept.iter().filter(|it| it.change != BranchChange::Removed);
    for it in made {
        let around = Path::new(&it.path).ancestors().skip(usize::from(!it.is_folder));
        for folder in around.map(with_slashes).filter(|folder| !folder.is_empty()) {
            let is_file = file_at(workspace, &folder).is_some();
            if is_file && !gone_files.contains(&*folder) {
                let text = tr_with("`{path}` is not a folder", &[("path", &folder)]);
                return Err(OsError::File(text));
            }
            if is_file || !is_there(&folder) {
                made_folders.insert(folder);
            }
        }
    }
    let gone = comparison.gone_folders.iter().filter(|folder| !is_left(folder));
    let gone_folders = gone.filter(|folder| workspace.root().join(folder).is_dir()).cloned();
    Ok(ChangeKind::FilesChanged {
        files,
        missed: Vec::new(),
        made_folders: made_folders.into_iter().collect(),
        gone_folders: gone_folders.collect(),
    })
}

/// Copies one file out of the copy. Another program of the person could change it just then.
fn copy_out(
    workspace: &Workspace,
    from: &Workspace,
    path: &str,
    place: &str,
) -> Result<os_core::FileVersion, OsError> {
    let changing =
        || OsError::File(tr_with("`{path}` is changing just now. Try again", &[("path", &path)]));
    let kept = format!("{TRASH}/{place}/after/{path}");
    let inner = format!("{place}/after/{path}");
    let target = workspace.trash().join(&inner);
    let before = file_at(from, path).ok_or_else(changing)?;
    copy(from.root(), path, &target).map_err(failed)?;
    let now = file_at(from, path).ok_or_else(changing)?;
    let is_same = (before.len(), modified(&before)) == (now.len(), modified(&now));
    if !is_same || from.inside(path).is_err() {
        return Err(changing());
    }
    let details = target.symlink_metadata().map_err(failed)?;
    Ok(version_of(&details, workspace.trash(), &inner, kept))
}

/// All or nothing.
fn swap(workspace: &Workspace, change: ChangeKind) -> Result<ChangeKind, OsError> {
    let Err(error) = workspace.swap(&change, false) else { return Ok(change) };
    let ChangeKind::FilesChanged { files, made_folders, gone_folders, .. } = &change else {
        return Err(error);
    };
    let is_in_trash = |kept: &str| workspace.inside(kept).is_ok_and(|full| is_present(&full));
    for file in files.iter().rev() {
        if let Some(after) = file.after.as_ref().filter(|after| !is_in_trash(&after.kept)) {
            workspace.move_to(&file.path, &after.kept)?;
        }
    }
    // Only the empty ones, and the inner ones come last.
    for folder in made_folders.iter().rev() {
        let _ = fs::remove_dir(workspace.inside(folder)?);
    }
    for folder in gone_folders {
        workspace.make_folder_again(folder).map_err(failed)?;
    }
    for file in files {
        if let Some(before) = file.before.as_ref().filter(|before| is_in_trash(&before.kept)) {
            workspace.move_to(&before.kept, &file.path)?;
        }
    }
    Err(error)
}

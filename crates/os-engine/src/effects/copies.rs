//! Copies of the files that a shell command changes, so that undo can bring them back.
//!
//! Nobody knows what a command will do. So every file gets a copy in the trash before it runs, and
//! only the copies of the files that changed are kept. This is for commands that the person did not
//! write, and it works on a background thread.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use os_core::{ChangeKind, FileSwap, FileVersion, OsError};

use super::workspace::{TRASH, Workspace, is_present, is_trash};

/// With more files than this in the workspace, nothing is copied.
const MAX_FILES: usize = 100_000;
/// Larger files are not copied, and small ones come first until there is this much.
const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// A file system may give two changes that follow each other the same time.
const SAME_MOMENT: Duration = Duration::from_millis(100);
/// The copies while a command runs. What a crash leaves here is removed at the next start.
const RUNNING: &str = "running";

/// All files and folders of the workspace, by their paths.
#[derive(Default)]
struct Look {
    files: BTreeMap<String, Metadata>,
    folders: BTreeSet<String>,
}

/// The workspace as it was before a command.
pub struct Copies {
    root: PathBuf,
    before: Look,
    began: SystemTime,
    /// Where the copies are, relative to the workspace.
    folder: String,
    copied: BTreeSet<String>,
}

impl Copies {
    /// `None` when there are too many files, or no place for copies.
    pub fn new(root: &Path) -> Option<Copies> {
        let mut before = Look::default();
        before.add_folder(root, "")?;
        let began = SystemTime::now();
        let folder = free_folder(root, RUNNING)?;
        let mut copies =
            Copies { root: root.into(), before, began, folder, copied: BTreeSet::new() };
        let mut by_size: Vec<_> =
            copies.before.files.iter().map(|(path, details)| (details.len(), path)).collect();
        by_size.sort();
        let mut bytes = 0;
        for (size, path) in by_size {
            bytes += size;
            if size > MAX_FILE_BYTES || bytes > MAX_BYTES {
                break;
            }
            // A file that can't be copied is told to the person if it changes.
            if copy(&root.join(path), &root.join(&copies.folder).join(path)).is_ok() {
                copies.copied.insert(path.clone());
            }
        }
        Some(copies)
    }

    /// Compares the workspace with how it was. Returns what undo needs, unless nothing changed.
    pub fn finish(self) -> Option<ChangeKind> {
        let change = self.changes();
        // It only has copies of files that are still the same.
        let _ = fs::remove_dir_all(self.root.join(&self.folder));
        change
    }

    fn changes(&self) -> Option<ChangeKind> {
        let mut now = Look::default();
        if now.add_folder(&self.root, "").is_none() {
            return Some(no_copies());
        }
        let before = &self.before;
        let paths: BTreeSet<&String> = before.files.keys().chain(now.files.keys()).collect();
        let changed: Vec<&String> =
            paths.into_iter().filter(|path| self.has_changed(path, &now)).collect();
        if changed.is_empty() {
            return None;
        }
        let Some(kept) = free_folder(&self.root, "command") else { return Some(no_copies()) };
        let (mut files, mut missed) = (Vec::new(), Vec::new());
        for path in changed {
            let old = format!("{kept}/before/{path}");
            let is_kept = self.copied.contains(path)
                && move_file(&self.root.join(&self.folder).join(path), &self.root.join(&old));
            if before.files.contains_key(path) && !is_kept {
                missed.push(path.clone());
                continue;
            }
            let before = is_kept.then(|| fs::metadata(self.root.join(&old)).ok()).flatten();
            let after = now.files.get(path);
            files.push(FileSwap {
                path: path.clone(),
                before: before.map(|details| version(&details, old)),
                after: after.map(|details| version(details, format!("{kept}/after/{path}"))),
            });
        }
        let made_folders = now.folders.difference(&before.folders).cloned().collect();
        let gone_folders = before.folders.difference(&now.folders).cloned().collect();
        Some(ChangeKind::FilesChanged { files, missed, made_folders, gone_folders })
    }

    fn has_changed(&self, path: &str, now: &Look) -> bool {
        let (Some(old), Some(new)) = (self.before.files.get(path), now.files.get(path)) else {
            return true;
        };
        if old.len() != new.len() || modified(old) != modified(new) {
            return true;
        }
        let recently = old.modified().is_ok_and(|at| at + SAME_MOMENT > self.began);
        let copy = self.root.join(&self.folder).join(path);
        recently
            && self.copied.contains(path)
            && fs::read(copy).ok() != fs::read(self.root.join(path)).ok()
    }
}

/// What the history says when nobody knows what a command changed. Undo can't take it back.
pub fn no_copies() -> ChangeKind {
    let (made_folders, gone_folders) = (Vec::new(), Vec::new());
    ChangeKind::FilesChanged { files: Vec::new(), missed: Vec::new(), made_folders, gone_folders }
}

impl Look {
    /// Adds what is in a folder. Links are left out, and so is the trash. `None` when it is too much.
    fn add_folder(&mut self, root: &Path, folder: &str) -> Option<()> {
        // What can't be read can't be brought back either.
        for entry in fs::read_dir(root.join(folder)).into_iter().flatten().flatten() {
            let (Ok(name), Ok(details)) = (entry.file_name().into_string(), entry.metadata())
            else {
                continue;
            };
            if folder.is_empty() && is_trash(&name) {
                continue;
            }
            let path = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            if details.is_dir() {
                self.add_folder(root, &path)?;
                self.folders.insert(path);
            } else if details.is_file() {
                self.files.insert(path, details);
            }
        }
        (self.files.len() + self.folders.len() <= MAX_FILES).then_some(())
    }
}

impl Workspace {
    /// Exchanges what a command left for what was there before, or the other way round. Does
    /// nothing at all when something else has changed one of the files since.
    pub(super) fn swap(&self, change: &ChangeKind, back: bool) -> Result<(), OsError> {
        let ChangeKind::FilesChanged { files, missed, made_folders, gone_folders } = change else {
            return Ok(());
        };
        if back && *change == no_copies() {
            let text = "there are no copies of what the command changed, so it stays as it is";
            return Err(OsError::File(text.into()));
        }
        let sides = |file: &FileSwap| {
            let (before, after) = (file.before.clone(), file.after.clone());
            if back { (after, before) } else { (before, after) }
        };
        let (new, old) =
            if back { (made_folders, gone_folders) } else { (gone_folders, made_folders) };
        for file in files {
            let (from, to) = sides(file);
            let in_the_way = self.inside(&file.path)?.is_dir() && !new.contains(&file.path);
            if in_the_way || self.version_at(&file.path)? != from.map(|it| (it.size, it.modified)) {
                let text = format!("`{}` was changed by something else", file.path);
                return Err(OsError::File(text));
            }
            if to.is_some_and(|to| !is_present(&self.root().join(to.kept))) {
                return Err(OsError::File(format!("the copy of `{}` is gone", file.path)));
            }
        }
        for file in files {
            if let (Some(from), _) = sides(file) {
                self.move_to(&file.path, &from.kept)?;
            }
        }
        // The inner folders are after the outer ones. One with something else in it stays.
        for folder in new.iter().rev() {
            let _ = fs::remove_dir(self.inside(folder)?);
        }
        for folder in old {
            let full = self.inside(folder)?;
            fs::create_dir_all(full)
                .map_err(|error| OsError::File(format!("can't make `{folder}`: {error}")))?;
        }
        for file in files {
            if let (_, Some(to)) = sides(file) {
                self.move_to(&to.kept, &file.path)?;
            }
        }
        if back && !missed.is_empty() {
            let text = format!("there is no copy of {}, so it stays as it is", missed.join(", "));
            return Err(OsError::File(text));
        }
        Ok(())
    }

    /// The text of one side of a [`FileSwap`], wherever it is now. `None` when it is not a text
    /// or not there any more.
    pub fn text_of(&self, path: &str, version: Option<&FileVersion>) -> Option<String> {
        let Some(version) = version else { return Some(String::new()) };
        let is_it = |path: &&str| {
            self.version_at(path).is_ok_and(|now| now == Some((version.size, version.modified)))
        };
        self.text_at([path, &version.kept].into_iter().find(is_it)?).ok().flatten()
    }

    /// The size and time of a file. `None` when there is no file, but nothing or a folder.
    fn version_at(&self, path: &str) -> Result<Option<(u64, u64)>, OsError> {
        let details = fs::symlink_metadata(self.inside(path)?).ok().filter(|it| !it.is_dir());
        Ok(details.map(|details| (details.len(), modified(&details))))
    }

    /// Removes the copies that were made for a command when SalmOS crashed.
    pub(super) fn clean_up(&self) {
        let entries = fs::read_dir(self.root().join(TRASH)).into_iter().flatten().flatten();
        for entry in entries {
            if entry.file_name().to_string_lossy().starts_with(&format!("{RUNNING}-")) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// The paths that a change is about.
pub fn paths(change: &ChangeKind) -> Vec<&String> {
    match change {
        ChangeKind::FileWritten { path, .. } | ChangeKind::FileTrashed { path, .. } => vec![path],
        ChangeKind::FileRenamed { path, new_path } => vec![path, new_path],
        ChangeKind::FilesChanged { files, missed, .. } => {
            files.iter().map(|file| &file.path).chain(missed).collect()
        }
        ChangeKind::Reverted { change, .. } => paths(change),
        _ => Vec::new(),
    }
}

/// Takes out the files that something else in SalmOS changed while the command ran, such as a note
/// that the person was writing. Undo must not take that back together with the command.
pub fn without(change: ChangeKind, touched: &[String]) -> Option<ChangeKind> {
    if change == no_copies() {
        return Some(change);
    }
    let ChangeKind::FilesChanged { mut files, mut missed, made_folders, gone_folders } = change
    else {
        return Some(change);
    };
    let is_free = |path: &str| !touched.iter().any(|it| Path::new(path).starts_with(it));
    files.retain(|file| is_free(&file.path));
    missed.retain(|path| is_free(path));
    let has_files = !files.is_empty() || !missed.is_empty();
    has_files.then_some(ChangeKind::FilesChanged { files, missed, made_folders, gone_folders })
}

/// Makes a new folder in the trash, such as `.trash/command-1`.
fn free_folder(root: &Path, name: &str) -> Option<String> {
    fs::create_dir_all(root.join(TRASH)).ok()?;
    (1..).map(|number| format!("{TRASH}/{name}-{number}")).find_map(
        |folder| match fs::create_dir(root.join(&folder)) {
            Ok(()) => Some(Some(folder)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(_) => Some(None),
        },
    )?
}

/// The copy keeps the time, so that a file that comes back has its old one.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::copy(from, to)?;
    // A file that is read-only gets the time of the copy.
    if let Ok(file) = File::options().write(true).open(to) {
        let _ = file.set_modified(fs::metadata(from)?.modified()?);
    }
    Ok(())
}

fn move_file(from: &Path, to: &Path) -> bool {
    let folder = to.parent().map_or(Ok(()), fs::create_dir_all);
    folder.and_then(|()| fs::rename(from, to)).is_ok()
}

fn version(details: &Metadata, kept: String) -> FileVersion {
    FileVersion { size: details.len(), modified: modified(details), kept }
}

/// Nanoseconds since 1970. 0 on a disk that does not know.
fn modified(details: &Metadata) -> u64 {
    let since = details.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    since.and_then(|since| u64::try_from(since.as_nanos()).ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests;

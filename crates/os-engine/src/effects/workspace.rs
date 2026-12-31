//! The workspace folder: the only files that apps and agents can reach.
//!
//! Paths are relative to the folder. A path that would leave it, also through a symbolic link,
//! is an error. Deleted files move to a hidden trash folder, so a delete can be undone.
//!
//! - [`trash`]: where that folder is.
//! - [`bringing`]: copies of what a person drops or pastes.
//! - [`bin`]: what people see of it.
//! - [`making`]: new folders and copies.
//! - [`names`]: what else a path can mean on Windows.
//! - [`paths`]: how a path becomes a full path, so that nothing leaves the folder.
//! - [`open_files`]: texts that are open as documents.
//! - [`whole_files`]: files that are not text.

pub mod bin;
mod bringing;
pub(super) mod making;
pub mod names;
mod open_files;
mod paths;
mod trash;
mod whole_files;

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use os_core::package::{ENDING, MANIFEST, MAX_BYTES};
use os_core::{ChangeKind, Command, OsError, fill, tr, tr_with};
use serde_json::{Value, json};

use super::beneath::{self, Place};
use super::{safe_write, text_file};
use crate::lua::local_times;

pub use bringing::Brought;
pub(crate) use bringing::Destination;
pub(crate) use open_files::Stamp;
pub(crate) use paths::is_present;
pub(super) use paths::is_trash;

/// The name of the trash in paths, also in the history. The folder itself is somewhere else.
pub(crate) const TRASH: &str = ".trash";
/// Why most things are in there: `.trash/deleted-1-plan.txt`.
const DELETED: &str = "deleted";
/// In bytes. There has to be room for more in a file name.
const MAX_TRASH_NAME: usize = 200;
/// Larger files are refused rather than cut, so that nobody saves half a file over a whole one.
const MAX_FILE_BYTES: u64 = MEGABYTE;
const MEGABYTE: u64 = 1024 * 1024;
#[derive(Debug, Clone)]
pub struct Workspace {
    root: PathBuf,
    trash: PathBuf,
}

/// A package can have a whole program in it. Everything else is text that somebody writes and reads.
fn most_bytes(path: &str) -> u64 {
    let is_package = path.ends_with(ENDING) || path.rsplit('/').next() == Some(MANIFEST);
    if is_package { MAX_BYTES } else { MAX_FILE_BYTES }
}

fn too_large(problem: &str, path: &str, most: u64) -> OsError {
    let size = most / MEGABYTE;
    OsError::File(fill(problem, &[("path", &path), ("size", &size)]))
}

impl Workspace {
    /// Opens the folder, and creates it the first time.
    pub fn open(folder: &Path) -> Result<Self, OsError> {
        Self::open_with(folder, trash::place)
    }

    /// The same for a folder that no command ever runs in, so its trash can be in it.
    pub(crate) fn without_shell(folder: &Path) -> Result<Self, OsError> {
        Self::open_with(folder, trash::place_inside)
    }

    fn open_with(folder: &Path, trash: impl Fn(&Path) -> PathBuf) -> Result<Self, OsError> {
        fs::create_dir_all(folder).map_err(|error| {
            file_error(tr("can't open `{path}`: {error}"), &folder.display(), error)
        })?;
        let root = folder.canonicalize().map_err(|error| {
            file_error(tr("can't open `{path}`: {error}"), &folder.display(), error)
        })?;
        let root = names::plain(root);
        let workspace = Workspace { trash: trash(&root), root };
        workspace.clean_up();
        Ok(workspace)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder that `.trash` in a path means.
    pub(crate) fn trash(&self) -> &Path {
        &self.trash
    }

    pub fn exists(&self, path: &str) -> bool {
        self.find_file(path).is_ok_and(|full| is_present(&full))
    }

    /// Fails when there is no such folder.
    pub fn folder(&self, path: &str) -> Result<(), OsError> {
        if self.find_file(path)?.is_dir() {
            return Ok(());
        }
        Err(OsError::File(tr_with("there is no folder `{path}`", &[("path", &path)])))
    }

    /// Finds the mistakes that make a question to the person pointless.
    pub fn check(&self, command: &Command) -> Result<(), OsError> {
        match command {
            Command::DeletePath { path } => self.deletable(path).map(drop),
            Command::RenamePath { path, new_path } => self.renamable(path, new_path).map(drop),
            Command::MakeFolder { path } => self.new_file(path).map(drop),
            Command::CopyPath { path, new_path } => self.copyable(path, new_path),
            Command::RestorePath { item } => self.in_bin(item).map(drop),
            Command::EmptyBin { items } => {
                items.iter().try_for_each(|it| self.in_bin(it).map(drop))
            }
            Command::WriteFile { path, .. } => self.current_text(path).map(drop),
            _ => Ok(()),
        }
    }

    /// Folders first, then by name.
    pub fn list(&self, path: &str) -> Result<Value, OsError> {
        let full = self.find_file(path)?;
        let failed = |error| file_error(tr("can't list `{path}`: {error}"), &path, error);
        let mut entries = Vec::new();
        let (root, inner) = self.real_spot(&full).map_err(failed)?;
        let folder = beneath::folder(root, &inner).map_err(failed)?;
        for entry in fs::read_dir(&folder).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if inner.as_os_str().is_empty() && is_trash(&name) {
                continue;
            }
            let details = fs::metadata(entry.path()).or_else(|_| entry.metadata());
            let details = details.map_err(failed)?;
            let size = if details.is_dir() { 0 } else { details.len() };
            entries.push((
                !details.is_dir(),
                name.to_lowercase(),
                name,
                size,
                changed_ms(&details),
            ));
        }
        entries.sort();
        let moments: Vec<u64> = entries.iter().map(|entry| entry.4).collect();
        let times = local_times(&moments)?;
        let entries: Vec<Value> = entries
            .into_iter()
            .zip(times)
            .map(|((is_file, _, name, size, _), changed)| {
                json!({ "name": name, "is_dir": !is_file, "size": size, "changed": changed })
            })
            .collect();
        Ok(json!({ "path": path, "entries": entries }))
    }

    pub fn read(&self, path: &str) -> Result<String, OsError> {
        self.current_text(path)?
            .ok_or_else(|| OsError::File(tr_with("`{path}` does not exist", &[("path", &path)])))
    }

    /// Writes a file and creates its folders. Returns the change, unless nothing changed.
    pub fn write(&self, path: &str, content: &str) -> Result<Option<ChangeKind>, OsError> {
        let before = self.current_text(path)?;
        let content = &*text_file::with_plain_ends(content);
        if before.as_deref() == Some(content) {
            return Ok(None);
        }
        if content.len() as u64 > most_bytes(path) {
            let problem = tr("`{path}` would be larger than {size} MB");
            return Err(too_large(problem, path, most_bytes(path)));
        }
        let made_folder = self.save(path, content)?;
        let after = content.into();
        Ok(Some(ChangeKind::FileWritten { path: path.into(), before, after, made_folder }))
    }

    /// The full path for a new file. Fails when there is something already.
    pub fn new_file(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.find_file(path)?;
        if is_present(&full) {
            return Err(OsError::File(tr_with("`{path}` already exists", &[("path", &path)])));
        }
        Ok(full)
    }

    /// A file that another part of the OS reads by itself, while it is held.
    pub(crate) fn existing(&self, path: &str) -> Result<Place, OsError> {
        let full = self.find_file(path)?;
        if !full.is_file() {
            return Err(OsError::File(tr_with("`{path}` is not a file", &[("path", &path)])));
        }
        let failed = |error| file_error(tr("can't open `{path}`: {error}"), &path, error);
        let (folder, inner) = self.real_spot(&full).map_err(failed)?;
        beneath::file(folder, &inner).map_err(failed)
    }

    /// The same for whoever wants an open file.
    pub(crate) fn existing_file(&self, path: &str) -> Result<File, OsError> {
        self.find_file(path)?;
        self.open_file(path)?.ok_or_else(|| making::missing(path))
    }

    /// Moves a file or a folder to the trash.
    pub fn delete(&self, path: &str) -> Result<ChangeKind, OsError> {
        let trash_path = self.throw_away(path, DELETED)?;
        Ok(ChangeKind::FileTrashed { path: path.into(), trash_path })
    }

    /// Gives a file or a folder another path.
    pub fn rename(&self, path: &str, new_path: &str) -> Result<ChangeKind, OsError> {
        self.renamable(path, new_path)?;
        self.move_to(path, new_path)?;
        Ok(ChangeKind::FileRenamed { path: path.into(), new_path: new_path.into() })
    }

    fn renamable(&self, path: &str, new_path: &str) -> Result<(), OsError> {
        self.deletable(path)?;
        self.find_file(new_path).map(drop)
    }

    /// Takes a file change back, or does it again. Refuses when the file has changed since, so
    /// that undo never destroys newer work.
    pub fn apply(&self, change: &ChangeKind, back: bool) -> Result<(), OsError> {
        match change {
            ChangeKind::FileTrashed { path, trash_path } if back => self.move_to(trash_path, path),
            ChangeKind::FileTrashed { path, trash_path } => self.move_to(path, trash_path),
            ChangeKind::FileRenamed { path, new_path } if back => self.move_to(new_path, path),
            ChangeKind::FileRenamed { path, new_path } => self.move_to(path, new_path),
            ChangeKind::FileWritten { path, before, after, made_folder } => {
                let after = Some(after);
                let (from, to) =
                    if back { (after, before.as_ref()) } else { (before.as_ref(), after) };
                if self.current_text(path)?.as_ref() != from {
                    return Err(OsError::File(tr_with(
                        "`{path}` was changed by something else",
                        &[("path", &path)],
                    )));
                }
                match to {
                    Some(content) => self.save(path, content).map(drop),
                    None => {
                        self.throw_away(path, "undone")?;
                        self.remove_empty_folders(path, made_folder.as_deref())
                    }
                }
            }
            ChangeKind::FilesChanged { .. } => self.swap(change, back),
            ChangeKind::Reverted { change, .. } => self.apply(change, !back),
            // The others are not about files.
            _ => Ok(()),
        }
    }

    /// Returns the outermost folder that it had to make.
    fn save(&self, path: &str, content: &str) -> Result<Option<String>, OsError> {
        self.find_file(path)?;
        let made_folder = self.missing_folder(path);
        let mut old = Vec::new();
        // One that can't be read has no style.
        if let Ok(Some(mut file)) = self.open_file(path) {
            let _ = file.read_to_end(&mut old);
        }
        self.write_bytes(path, text_file::in_the_style_of(&old, content).as_bytes())?;
        Ok(made_folder)
    }

    /// Writes over a file, or makes it with its folders.
    fn write_bytes(&self, path: &str, bytes: &[u8]) -> Result<(), OsError> {
        let failed = |error| file_error(tr("can't write `{path}`: {error}"), &path, error);
        self.make_around(path).map_err(failed)?;
        safe_write::replace(&self.target(path)?, bytes).map_err(failed)
    }

    /// The outermost folder that has to be made for a file or folder with this path.
    pub fn missing_folder(&self, path: &str) -> Option<String> {
        let folders = Path::new(path).ancestors().skip(1);
        let missing = folders.take_while(|folder| !is_present(&self.root.join(folder))).last();
        missing.map(names::with_slashes)
    }

    /// Removes the folders that were made for the file `path`, unless something else is in them.
    fn remove_empty_folders(&self, path: &str, outermost: Option<&str>) -> Result<(), OsError> {
        let Some(outermost) = outermost else { return Ok(()) };
        for folder in Path::new(path).ancestors().skip(1) {
            if !folder.starts_with(outermost)
                || fs::remove_dir(self.inside(&folder.to_string_lossy())?).is_err()
            {
                break;
            }
        }
        Ok(())
    }

    /// Renames inside the workspace. Never replaces anything.
    pub(crate) fn move_to(&self, from: &str, to: &str) -> Result<(), OsError> {
        let (source, target) = (self.inside(from)?, self.inside(to)?);
        // A Mac says that `Plan.txt` is there when only `plan.txt` is. That is the file itself.
        let is_same = !source.is_symlink()
            && source
                .canonicalize()
                .ok()
                .is_some_and(|real| target.canonicalize().ok() == Some(real));
        if !is_present(&source) {
            return Err(making::missing(from));
        }
        if is_present(&target) && !is_same {
            return Err(OsError::File(tr_with("`{to}` already exists", &[("to", &to)])));
        }
        let failed = |error| file_error(tr("can't move `{path}`: {error}"), &from, error);
        self.make_around(to).map_err(failed)?;
        fs::rename(source, self.inside(to)?).map_err(failed)
    }

    // Four ways to read a text. They differ only in the trash and the limit of the size:
    //
    // | Reader         | The trash        | The limit          |
    // | :--            | :--              | :--                |
    // | `current_text` | out of reach     | the usual one      |
    // | `text_within`  | out of reach     | given              |
    // | `text_at`      | may be read      | the usual one      |
    // | `text_up_to`   | may be read      | given: all use it  |

    /// The text in a file, or `None` when there is no file. Fails for anything that is not a
    /// text file of a sensible size, and for the trash.
    fn current_text(&self, path: &str) -> Result<Option<String>, OsError> {
        self.text_within(path, most_bytes(path))
    }

    /// The same with another limit, in bytes.
    fn text_within(&self, path: &str, most: u64) -> Result<Option<String>, OsError> {
        self.find_file(path)?;
        self.text_up_to(path, most)
    }

    /// The same as `current_text` for a file that may be in the trash, such as an old version.
    pub(crate) fn text_at(&self, path: &str) -> Result<Option<String>, OsError> {
        self.text_up_to(path, most_bytes(path))
    }

    /// The reader behind the other three: the trash may be read, and `most` is the limit in bytes.
    fn text_up_to(&self, path: &str, most: u64) -> Result<Option<String>, OsError> {
        let Some(bytes) = self.bytes_up_to(path, most)? else { return Ok(None) };
        let text = text_file::read(bytes);
        text.map(Some).ok_or_else(|| {
            OsError::File(tr_with("`{path}` is not a text file", &[("path", &path)]))
        })
    }

    /// What is in a file. The trash may be read too.
    pub(crate) fn bytes_up_to(&self, path: &str, most: u64) -> Result<Option<Vec<u8>>, OsError> {
        let failed = |error| file_error(tr("can't read `{path}`: {error}"), &path, error);
        let Some(mut file) = self.open_file(path)? else { return Ok(None) };
        if file.metadata().map_err(failed)?.len() > most {
            return Err(too_large(tr("`{path}` is larger than {size} MB"), path, most));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(failed)?;
        Ok(Some(bytes))
    }

    fn deletable(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.find_file(path)?;
        if full == self.root {
            return Err(OsError::File(tr("the workspace itself can't be deleted").into()));
        }
        if !is_present(&full) {
            return Err(OsError::File(tr_with("`{path}` does not exist", &[("path", &path)])));
        }
        Ok(full)
    }

    /// Moves something to the trash and returns its new path, such as
    /// `.trash/undone-1-notes.txt`. Every `reason` has its own numbers, because redoing a
    /// delete needs the same place again.
    ///
    /// What is deleted has the time as its number. The person can empty the bin, and then an undo must not
    /// find something else in the same place.
    fn throw_away(&self, path: &str, reason: &str) -> Result<String, OsError> {
        let full = self.deletable(path)?;
        let name = full.file_name().unwrap_or_default().to_string_lossy();
        let name = &name[..name.floor_char_boundary(MAX_TRASH_NAME)];
        let is_for_bin = reason == DELETED;
        let mut number = if is_for_bin { ms_of(SystemTime::now()) } else { 1 };
        loop {
            let trash_path = format!("{TRASH}/{reason}-{number}-{name}");
            let is_taken = is_for_bin && self.knows_place(number);
            if !is_taken && !is_present(&self.inside(&trash_path)?) {
                self.move_to(path, &trash_path)?;
                if is_for_bin {
                    self.remember_place(number, path);
                }
                return Ok(trash_path);
            }
            number += 1;
        }
    }
}

/// `what` is a sentence with a place for the path and one for the error.
fn file_error(what: &str, path: &dyn std::fmt::Display, error: io::Error) -> OsError {
    OsError::File(fill(what, &[("path", &path), ("error", &error)]))
}

/// 0 on a disk that does not know.
fn changed_ms(details: &fs::Metadata) -> u64 {
    details.modified().map_or(0, ms_of)
}

fn ms_of(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

#[cfg(test)]
mod tests;

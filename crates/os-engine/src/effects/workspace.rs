//! The workspace folder: the only files that apps and agents can reach.
//!
//! Paths are relative to the folder. A path that would leave it, also through a symbolic link,
//! is an error. Deleted files move to a hidden trash folder, so a delete can be undone.
//!
//! - [`trash`]: where that folder is.
//! - [`bin`]: what people see of it.
//! - [`making`]: new folders and copies.
//! - [`names`]: what else a path can mean on Windows.
//! - [`open_files`]: texts that are open as documents.
//! - [`whole_files`]: files that are not text.

pub mod bin;
pub(super) mod making;
pub mod names;
mod open_files;
mod trash;
mod whole_files;

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use os_core::package::{ENDING, MANIFEST, MAX_BYTES};
use os_core::{ChangeKind, Command, OsError, fill, to_translate, tr, tr_with};
use serde_json::{Value, json};

use super::{safe_write, text_file};
use crate::lua::local_times;

pub(crate) use open_files::Stamp;

/// The name of the trash in paths, also in the history. The folder itself is somewhere else.
pub(crate) const TRASH: &str = ".trash";
/// Why most things are in there: `.trash/deleted-1-plan.txt`.
const DELETED: &str = "deleted";
/// In bytes. There has to be room for more in a file name.
const MAX_TRASH_NAME: usize = 200;
/// Larger files are refused rather than cut, so that nobody saves half a file over a whole one.
const MAX_FILE_BYTES: u64 = MEGABYTE;
const MEGABYTE: u64 = 1024 * 1024;
/// For Windows, where the words of a model or a habit of a person can differ from this.
const HINT: &str =
    to_translate("Write it from the workspace and with `/`, such as `notes/ideas.txt`");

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
        self.resolve(path).is_ok_and(|full| is_present(&full))
    }

    /// Fails when there is no such folder.
    pub fn folder(&self, path: &str) -> Result<(), OsError> {
        if self.resolve(path)?.is_dir() {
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
        let folder = self.resolve(path)?;
        let failed = |error| file_error(tr("can't list `{path}`: {error}"), &path, error);
        let mut entries = Vec::new();
        for entry in fs::read_dir(&folder).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if folder == self.root && is_trash(&name) {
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
        let full = self.resolve(path)?;
        if is_present(&full) {
            return Err(OsError::File(tr_with("`{path}` already exists", &[("path", &path)])));
        }
        Ok(full)
    }

    /// The full path of something that another part of the OS reads by itself.
    pub fn existing(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.resolve(path)?;
        if !full.is_file() {
            return Err(OsError::File(tr_with("`{path}` is not a file", &[("path", &path)])));
        }
        Ok(full)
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
        self.resolve(new_path).map(drop)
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
        let full = self.resolve(path)?;
        let made_folder = self.missing_folder(path);
        if let Some(folder) = full.parent() {
            fs::create_dir_all(folder)
                .map_err(|error| file_error(tr("can't write `{path}`: {error}"), &path, error))?;
        }
        let old = fs::read(&full).unwrap_or_default();
        let content = text_file::in_the_style_of(&old, content);
        safe_write::write(&full, &content)
            .map_err(|error| file_error(tr("can't write `{path}`: {error}"), &path, error))?;
        Ok(made_folder)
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
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)
                .map_err(|error| file_error(tr("can't move `{path}`: {error}"), &from, error))?;
        }
        fs::rename(source, target)
            .map_err(|error| file_error(tr("can't move `{path}`: {error}"), &from, error))
    }

    /// The text in a file, or `None` when there is no file. Fails for anything that is not a
    /// text file of a sensible size.
    fn current_text(&self, path: &str) -> Result<Option<String>, OsError> {
        self.text_within(path, most_bytes(path))
    }

    /// The same with another limit.
    fn text_within(&self, path: &str, most: u64) -> Result<Option<String>, OsError> {
        self.resolve(path)?;
        self.text_up_to(path, most)
    }

    /// The same for a file that may be in the trash.
    pub(crate) fn text_at(&self, path: &str) -> Result<Option<String>, OsError> {
        self.text_up_to(path, most_bytes(path))
    }

    fn text_up_to(&self, path: &str, most: u64) -> Result<Option<String>, OsError> {
        let full = self.inside(path)?;
        if !is_present(&full) {
            return Ok(None);
        }
        let details = fs::metadata(&full)
            .map_err(|error| file_error(tr("can't read `{path}`: {error}"), &path, error))?;
        if !details.is_file() {
            return Err(OsError::File(tr_with("`{path}` is not a file", &[("path", &path)])));
        }
        if details.len() > most {
            return Err(too_large(tr("`{path}` is larger than {size} MB"), path, most));
        }
        let bytes = fs::read(&full)
            .map_err(|error| file_error(tr("can't read `{path}`: {error}"), &path, error))?;
        let text = text_file::read(bytes);
        text.map(Some).ok_or_else(|| {
            OsError::File(tr_with("`{path}` is not a text file", &[("path", &path)]))
        })
    }

    fn deletable(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.resolve(path)?;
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

    /// Like [`Workspace::inside`], but the trash is out of reach too.
    fn resolve(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.inside(path)?;
        let in_trash = || OsError::Denied(tr_with("`{path}` is in the bin", &[("path", &path)]));
        if full.starts_with(&self.trash) {
            return Err(in_trash());
        }
        let real = deepest_real_path(&full);
        for candidate in [Some(&full), real.as_ref()].into_iter().flatten() {
            let first = candidate.strip_prefix(&self.root).ok().and_then(|p| p.iter().next());
            if first.is_some_and(|name| is_trash(&name.to_string_lossy())) {
                return Err(in_trash());
            }
        }
        Ok(full)
    }

    /// Models like to write the whole path of a file. The same path, from the workspace.
    pub fn from_root<'a>(&self, path: &'a str) -> &'a str {
        let rest = self.root.to_str().and_then(|root| path.strip_prefix(root));
        match rest.map(|rest| rest.strip_prefix('/').unwrap_or(rest)) {
            Some("") => ".",
            // `/home/dani-2` is not in `/home/dani`.
            Some(rest) if path.len() - rest.len() > self.root.as_os_str().len() => rest,
            _ => path,
        }
    }

    /// Where something really is after following links, from the workspace. `None` for what is out of
    /// reach.
    pub fn real(&self, path: &str) -> Option<String> {
        let full = self.resolve(path).ok()?;
        let exists = full.ancestors().find(|part| is_present(part))?;
        let real = deepest_real_path(&full)?.join(full.strip_prefix(exists).ok()?);
        Some(names::with_slashes(real.strip_prefix(&self.root).ok()?))
    }

    /// The full path of something in the workspace or the trash, which may not exist yet.
    pub(crate) fn inside(&self, path: &str) -> Result<PathBuf, OsError> {
        let outside = || OsError::Denied(format!("`{path}` is outside the workspace"));
        if cfg!(windows) && !names::are_ordinary(path) {
            return Err(OsError::Denied(format!(
                "{} {}",
                tr_with("`{path}` is not a path that works here.", &[("path", &path)]),
                tr(HINT)
            )));
        }
        let mut inner = PathBuf::new();
        for part in Path::new(path).components() {
            match part {
                Component::Normal(name) => inner.push(name),
                Component::CurDir => {}
                _ => return Err(outside()),
            }
        }
        let (folder, inner) = match inner.strip_prefix(TRASH) {
            Ok(inner) => (&self.trash, inner),
            Err(_) => (&self.root, &*inner),
        };
        let full = folder.join(inner);
        match deepest_real_path(&full) {
            Some(real) if real.starts_with(folder) => Ok(full),
            _ => Err(outside()),
        }
    }
}

/// Where `path` really is after following links, looking at the deepest part that exists.
/// `None` when a link points nowhere, because writing to it would create its target.
fn deepest_real_path(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|part| is_present(part))?.canonicalize().ok().map(names::plain)
}

/// Unlike `Path::exists`, this is also true for a link that points nowhere.
pub(crate) fn is_present(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Some file systems ignore case, so `.Trash` is the same folder there.
pub(super) fn is_trash(name: &str) -> bool {
    name.eq_ignore_ascii_case(TRASH)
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

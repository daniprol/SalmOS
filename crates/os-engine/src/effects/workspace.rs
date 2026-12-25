//! The workspace folder: the only files that apps and agents can reach.
//!
//! Paths are relative to the folder. A path that would leave it, also through a symbolic link,
//! is an error. Deleted files move to a hidden trash folder, so a delete can be undone.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use os_core::{ChangeKind, Command, OsError};
use serde_json::{Value, json};

const TRASH: &str = ".trash";
/// Larger files are refused rather than cut, so that nobody saves half a file over a whole one.
const MAX_FILE_BYTES: u64 = 1024 * 1024;

pub struct Workspace {
    root: PathBuf,
}

impl Workspace {
    /// Opens the folder, and creates it the first time.
    pub fn open(folder: &Path) -> Result<Self, OsError> {
        fs::create_dir_all(folder).map_err(|error| file_error("open", &folder.display(), error))?;
        let root =
            folder.canonicalize().map_err(|error| file_error("open", &folder.display(), error))?;
        Ok(Workspace { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn exists(&self, path: &str) -> bool {
        self.resolve(path).is_ok_and(|full| is_present(&full))
    }

    /// Finds the mistakes that make a question to the person pointless.
    pub fn check(&self, command: &Command) -> Result<(), OsError> {
        match command {
            Command::DeletePath { path } => self.deletable(path).map(drop),
            Command::WriteFile { path, .. } => self.current_text(path).map(drop),
            _ => Ok(()),
        }
    }

    /// Folders first, then by name.
    pub fn list(&self, path: &str) -> Result<Value, OsError> {
        let folder = self.resolve(path)?;
        let failed = |error| file_error("list", &path, error);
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
            entries.push((!details.is_dir(), name.to_lowercase(), name, size));
        }
        entries.sort();
        let entries: Vec<Value> = entries
            .into_iter()
            .map(|(is_file, _, name, size)| json!({ "name": name, "is_dir": !is_file, "size": size }))
            .collect();
        Ok(json!({ "path": path, "entries": entries }))
    }

    pub fn read(&self, path: &str) -> Result<String, OsError> {
        self.current_text(path)?.ok_or_else(|| OsError::File(format!("`{path}` does not exist")))
    }

    /// Writes a file and creates its folders. Returns the change, unless nothing changed.
    pub fn write(&self, path: &str, content: &str) -> Result<Option<ChangeKind>, OsError> {
        let before = self.current_text(path)?;
        if before.as_deref() == Some(content) {
            return Ok(None);
        }
        if content.len() as u64 > MAX_FILE_BYTES {
            return Err(OsError::File(format!("`{path}` would be larger than 1 MB")));
        }
        self.save(path, content)?;
        Ok(Some(ChangeKind::FileWritten { path: path.into(), before, after: content.into() }))
    }

    /// Moves a file or a folder to the trash.
    pub fn delete(&self, path: &str) -> Result<ChangeKind, OsError> {
        let trash_path = self.throw_away(path, "deleted")?;
        Ok(ChangeKind::FileTrashed { path: path.into(), trash_path })
    }

    /// Takes a file change back, or does it again. Refuses when the file has changed since, so
    /// that undo never destroys newer work.
    pub fn apply(&self, change: &ChangeKind, back: bool) -> Result<(), OsError> {
        match change {
            ChangeKind::App { .. } => Ok(()),
            ChangeKind::FileTrashed { path, trash_path } if back => self.move_to(trash_path, path),
            ChangeKind::FileTrashed { path, trash_path } => self.move_to(path, trash_path),
            ChangeKind::FileWritten { path, before, after } => {
                let after = Some(after);
                let (from, to) =
                    if back { (after, before.as_ref()) } else { (before.as_ref(), after) };
                if self.current_text(path)?.as_ref() != from {
                    return Err(OsError::File(format!("`{path}` was changed by something else")));
                }
                match to {
                    Some(content) => self.save(path, content),
                    None => self.throw_away(path, "undone").map(drop),
                }
            }
        }
    }

    fn save(&self, path: &str, content: &str) -> Result<(), OsError> {
        let full = self.resolve(path)?;
        if let Some(folder) = full.parent() {
            fs::create_dir_all(folder).map_err(|error| file_error("write", &path, error))?;
        }
        fs::write(&full, content).map_err(|error| file_error("write", &path, error))
    }

    /// Renames inside the workspace. Never replaces anything.
    fn move_to(&self, from: &str, to: &str) -> Result<(), OsError> {
        let (source, target) = (self.inside(from)?, self.inside(to)?);
        if is_present(&target) {
            return Err(OsError::File(format!("`{to}` already exists")));
        }
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(|error| file_error("move", &from, error))?;
        }
        fs::rename(source, target).map_err(|error| file_error("move", &from, error))
    }

    /// The text in a file, or `None` when there is no file. Fails for anything that is not a
    /// text file of a sensible size.
    fn current_text(&self, path: &str) -> Result<Option<String>, OsError> {
        let full = self.resolve(path)?;
        if !is_present(&full) {
            return Ok(None);
        }
        let details = fs::metadata(&full).map_err(|error| file_error("read", &path, error))?;
        if !details.is_file() {
            return Err(OsError::File(format!("`{path}` is not a file")));
        }
        if details.len() > MAX_FILE_BYTES {
            return Err(OsError::File(format!("`{path}` is larger than 1 MB")));
        }
        let bytes = fs::read(&full).map_err(|error| file_error("read", &path, error))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| OsError::File(format!("`{path}` is not a text file")))?;
        Ok(Some(text))
    }

    fn deletable(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.resolve(path)?;
        if full == self.root {
            return Err(OsError::File("the workspace itself can't be deleted".into()));
        }
        if !is_present(&full) {
            return Err(OsError::File(format!("`{path}` does not exist")));
        }
        Ok(full)
    }

    /// Moves something to the trash and returns its new path, such as
    /// `.trash/deleted-1-notes.txt`. Every `reason` has its own numbers, because redoing a
    /// delete needs the same place again.
    fn throw_away(&self, path: &str, reason: &str) -> Result<String, OsError> {
        let full = self.deletable(path)?;
        let name = full.file_name().unwrap_or_default().to_string_lossy();
        let mut number = 1;
        loop {
            let trash_path = format!("{TRASH}/{reason}-{number}-{name}");
            if !is_present(&self.root.join(&trash_path)) {
                self.move_to(path, &trash_path)?;
                return Ok(trash_path);
            }
            number += 1;
        }
    }

    /// Like [`Workspace::inside`], but the trash is out of reach too.
    fn resolve(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.inside(path)?;
        let real = deepest_real_path(&full);
        for candidate in [Some(&full), real.as_ref()].into_iter().flatten() {
            let first = candidate.strip_prefix(&self.root).ok().and_then(|p| p.iter().next());
            if first.is_some_and(|name| is_trash(&name.to_string_lossy())) {
                return Err(OsError::Denied(format!("`{path}` is in the trash")));
            }
        }
        Ok(full)
    }

    /// The full path of something in the workspace, which may not exist yet.
    fn inside(&self, path: &str) -> Result<PathBuf, OsError> {
        let outside = || OsError::Denied(format!("`{path}` is outside the workspace"));
        let mut full = self.root.clone();
        for part in Path::new(path).components() {
            match part {
                Component::Normal(name) => full.push(name),
                Component::CurDir => {}
                _ => return Err(outside()),
            }
        }
        match deepest_real_path(&full) {
            Some(real) if real.starts_with(&self.root) => Ok(full),
            _ => Err(outside()),
        }
    }
}

/// Where `path` really is after following links, looking at the deepest part that exists.
/// `None` when a link points nowhere, because writing to it would create its target.
fn deepest_real_path(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|part| is_present(part))?.canonicalize().ok()
}

/// Unlike `Path::exists`, this is also true for a link that points nowhere.
fn is_present(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Some file systems ignore case, so `.Trash` is the same folder there.
fn is_trash(name: &str) -> bool {
    name.eq_ignore_ascii_case(TRASH)
}

fn file_error(action: &str, path: &dyn std::fmt::Display, error: io::Error) -> OsError {
    OsError::File(format!("can't {action} `{path}`: {error}"))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn workspace() -> (tempfile::TempDir, Workspace) {
        let folder = tempfile::tempdir().unwrap();
        let workspace = Workspace::open(&folder.path().join("home")).unwrap();
        (folder, workspace)
    }

    #[test]
    fn paths_cannot_leave_the_workspace() {
        let (folder, workspace) = workspace();
        fs::write(folder.path().join("secret.txt"), "secret").unwrap();
        symlink(folder.path(), workspace.root().join("up")).unwrap();
        symlink(folder.path().join("new.txt"), workspace.root().join("dangling")).unwrap();

        for path in ["../secret.txt", "/etc/passwd", "a/../../secret.txt", "up/secret.txt"] {
            assert!(matches!(workspace.read(path), Err(OsError::Denied(_))), "{path}");
        }
        for path in ["../new.txt", "up/new.txt", "up/deep/new.txt", "dangling"] {
            assert!(matches!(workspace.write(path, "x"), Err(OsError::Denied(_))), "{path}");
        }
        assert!(workspace.delete("up/secret.txt").is_err());
        assert!(!folder.path().join("new.txt").exists());
        assert!(folder.path().join("secret.txt").exists());
    }

    #[test]
    fn folders_come_first_and_the_trash_is_hidden() {
        let (_folder, workspace) = workspace();
        for path in ["beta.txt", "Alpha.txt", "zoo/lion.txt", "old.txt"] {
            workspace.write(path, "text").unwrap();
        }
        workspace.delete("old.txt").unwrap();

        let listing = workspace.list(".").unwrap();
        let names: Vec<&str> = listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["zoo", "Alpha.txt", "beta.txt"]);
        assert_eq!(listing["entries"][1], json!({"name": "Alpha.txt", "is_dir": false, "size": 4}));
        assert!(workspace.list(".trash").is_err());
        assert!(workspace.read("./.TRASH/deleted-1-old.txt").is_err());
    }

    #[test]
    fn a_deleted_folder_comes_back_whole() {
        let (_folder, workspace) = workspace();
        workspace.write("docs/a.txt", "a").unwrap();
        let change = workspace.delete("docs").unwrap();
        assert!(!workspace.exists("docs"));
        workspace.apply(&change, true).unwrap();
        assert_eq!(workspace.read("docs/a.txt").unwrap(), "a");
        workspace.apply(&change, false).unwrap();
        assert!(!workspace.exists("docs"));
    }

    #[test]
    fn undo_refuses_to_destroy_newer_work() {
        let (_folder, workspace) = workspace();
        let change = workspace.write("a.txt", "one").unwrap().unwrap();
        fs::write(workspace.root().join("a.txt"), "edited elsewhere").unwrap();
        assert!(workspace.apply(&change, true).is_err());
        assert_eq!(workspace.read("a.txt").unwrap(), "edited elsewhere");
    }

    #[test]
    fn files_that_are_not_text_are_left_alone() {
        let (_folder, workspace) = workspace();
        fs::write(workspace.root().join("photo.png"), [0x89, 0xff, 0x00]).unwrap();
        assert!(workspace.read("photo.png").is_err());
        assert!(workspace.write("photo.png", "text").is_err());
        assert_eq!(fs::read(workspace.root().join("photo.png")).unwrap(), [0x89, 0xff, 0x00]);
        assert!(workspace.delete(".").is_err());
    }
}

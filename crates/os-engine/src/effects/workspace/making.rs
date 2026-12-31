//! New folders, and copies of files and folders. Both never replace anything.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use os_core::{ChangeKind, OsError, tr, tr_with};
use serde_json::json;

use super::{TRASH, Workspace, file_error, is_present, names};
use crate::effects::beneath::{self, hold, to_write};

impl Workspace {
    /// Makes a folder, and the folders around it. Undo takes all of them away.
    pub fn make_folder(&self, path: &str) -> Result<ChangeKind, OsError> {
        let full = self.new_file(path)?;
        let outermost =
            Path::new(path).ancestors().take_while(|it| !is_present(&self.root.join(it)));
        let made = outermost.last().map_or(path.into(), names::with_slashes);
        self.make_folders(&full).map_err(|error| cant_make(path, error))?;
        Ok(ChangeKind::PathMade { path: made, kept: None })
    }

    /// Finds the mistakes in a copy before anything happens.
    pub(super) fn copyable(&self, path: &str, new_path: &str) -> Result<(), OsError> {
        self.deletable(path)?;
        self.find_file(new_path)?;
        // Links can lead back into the folder.
        let (from, to) = (self.real(path), self.real(new_path));
        let is_inside = from.zip(to).is_some_and(|(from, to)| to.starts_with(&format!("{from}/")));
        if is_inside {
            return Err(OsError::File(tr_with(
                "`{path}` can't be copied into itself",
                &[("path", &path)],
            )));
        }
        Ok(())
    }

    /// Copies a file or a folder with everything in it. Returns where the copy is, because its name may
    /// have been taken.
    pub fn copy(&self, path: &str, new_path: &str) -> Result<(String, ChangeKind), OsError> {
        self.copyable(path, new_path)?;
        let source = self.deletable(path)?;
        let details = fs::symlink_metadata(&source).map_err(|error| cant_copy(path, error))?;
        let copy = self.take_free_name(new_path, details.is_dir())?;
        let done = self.spot(&source).and_then(|(root, inner)| self.fill(&copy, root, &inner));
        if let Err(error) = done {
            // Half a copy is of no use, and nobody has seen it yet.
            let _ = remove(&self.resolve(&copy)?);
            return Err(cant_copy(path, error));
        }
        Ok((copy.clone(), ChangeKind::PathMade { path: copy, kept: None }))
    }

    /// Writes a new file. Returns where it is, because its name may have been taken.
    pub fn make_file(&self, path: &str, bytes: &[u8]) -> Result<(String, ChangeKind), OsError> {
        let path = self.take_free_name(path, false)?;
        let full = self.resolve(&path)?;
        let written = to_write().open(&full).and_then(|mut file| file.write_all(bytes));
        if let Err(error) = written {
            let _ = remove(&full);
            return Err(cant_make(&path, error));
        }
        Ok((path.clone(), ChangeKind::PathMade { path, kept: None }))
    }

    /// Makes an empty file or folder with this name or, when it is taken, with a similar one. So nobody
    /// else can take it before it gets its content.
    pub(super) fn take_free_name(&self, path: &str, is_dir: bool) -> Result<String, OsError> {
        self.find_file(path)?;
        self.make_around(path).map_err(|error| cant_make(path, error))?;
        let mut path = path.to_string();
        loop {
            let full = self.resolve(&path)?;
            let made = if is_dir { fs::create_dir(full) } else { File::create_new(full).map(drop) };
            match made {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    path = next_name(&path, is_dir);
                }
                Err(error) => return Err(cant_make(&path, error)),
            }
        }
    }

    /// Copies everything in `from`, a path in the folder `root`, to what [`Workspace::take_free_name`] made.
    pub(super) fn fill(&self, path: &str, root: &Path, from: &Path) -> io::Result<()> {
        let full = self.find_file(path).map_err(io::Error::other)?;
        copy_all((root, from), self.spot(&full)?)
    }

    /// A path like this one where nothing is yet.
    pub(super) fn free_name(&self, path: &str, is_dir: bool) -> Result<String, OsError> {
        let mut path = path.to_string();
        while self.exists(&path) {
            path = next_name(&path, is_dir);
        }
        Ok(path)
    }

    /// Undo and redo of [`ChangeKind::PathMade`]. What is in it by now goes along into the bin, so nothing
    /// is lost. `kept` is where it is there.
    pub fn unmake(&self, path: &str, kept: &mut Option<String>, back: bool) -> Result<(), OsError> {
        if back {
            let is_empty = self.list(path).is_ok_and(|it| it["entries"] == json!([]));
            *kept = Some(self.throw_away(path, if is_empty { "undone" } else { super::DELETED })?);
            return Ok(());
        }
        if let Some(place) = kept {
            self.move_to(place, path)?;
            *kept = None;
        }
        Ok(())
    }
}

/// `plan.txt` becomes `plan (2).txt`, and that `plan (3).txt`.
pub fn next_name(path: &str, is_dir: bool) -> String {
    let (folder, name) = path.rsplit_once('/').map_or(("", path), |(folder, name)| (folder, name));
    let (start, ending) = match name.rfind('.') {
        Some(at) if at > 0 && !is_dir => name.split_at(at),
        _ => (name, ""),
    };
    let numbered = start.strip_suffix(')').and_then(|start| start.rsplit_once(" ("));
    let numbered = numbered.and_then(|(start, number)| Some((start, number.parse::<u32>().ok()?)));
    // `Trip (2025)` is no copy.
    let numbered = numbered.filter(|(_, number)| *number < 1000);
    let (start, number) = numbered.unwrap_or((start, 1));
    let name = format!("{start} ({}){ending}", number + 1);
    if folder.is_empty() { name } else { format!("{folder}/{name}") }
}

/// Fills `to`, which is there and empty. Both are a folder and a path in it. A link stays a link: what it leads to can be
/// anywhere.
fn copy_all(from: (&Path, &Path), to: (&Path, PathBuf)) -> io::Result<()> {
    let (source, target) = (hold(from.0, from.1)?, hold(to.0, &to.1)?);
    let details = fs::symlink_metadata(&source)?;
    if details.is_symlink() {
        fs::remove_file(&target)?;
        return copy_link(&source, &target);
    }
    if details.is_file() {
        return beneath::copy(from.0, from.1, &target);
    }
    if !details.is_dir() {
        return Err(io::Error::other(tr("it is no file and no folder")));
    }
    for (name, details) in beneath::entries(from.0, from.1)? {
        let inner = to.1.join(&name);
        let target = hold(to.0, &inner)?;
        if details.is_dir() {
            fs::create_dir(&target)?
        } else {
            File::create_new(&target).map(drop)?
        }
        copy_all((from.0, &from.1.join(name)), (to.0, inner))?;
    }
    Ok(())
}

#[cfg(unix)]
fn copy_link(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(source)?, target)
}

/// Windows lets only some people make links.
#[cfg(not(unix))]
fn copy_link(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::Error::other(tr("it is a link")))
}

/// Deletes a file, a link or a folder with everything in it, and follows no link.
pub(super) fn remove(full: &Path) -> io::Result<()> {
    let details = fs::symlink_metadata(full)?;
    if details.is_dir() {
        fs::remove_dir_all(full)
    } else if details.is_symlink() {
        // On Windows a link to a folder is a folder.
        fs::remove_file(full).or_else(|_| fs::remove_dir(full))
    } else {
        fs::remove_file(full)
    }
}

fn cant_make(path: &str, error: io::Error) -> OsError {
    file_error(tr("can't make `{path}`: {error}"), &path, error)
}

fn cant_copy(path: &str, error: io::Error) -> OsError {
    file_error(tr("can't copy `{path}`: {error}"), &path, error)
}

/// What is missing when something can't be moved.
pub(super) fn missing(path: &str) -> OsError {
    match path.strip_prefix(TRASH) {
        Some(_) => OsError::File(tr("it is not in the bin any more").into()),
        None => OsError::File(tr_with("`{path}` does not exist", &[("path", &path)])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_gets_a_number() {
        for (name, next) in [
            ("plan.txt", "plan (2).txt"),
            ("notes/plan (2).txt", "notes/plan (3).txt"),
            (".env", ".env (2)"),
            ("a.b/c", "a.b/c (2)"),
            ("Trip (2025).md", "Trip (2025) (2).md"),
        ] {
            assert_eq!(next_name(name, false), next);
        }
        assert_eq!(next_name("v1.2", true), "v1.2 (2)");
    }
}

//! The end of an agent's work on a copy: all files go into a new folder, which nothing that it started can reach.
//!
//! A command can leave a program behind that hides from whoever ends it. It would still have the right to change the old
//! folder, also after the person looked at the changes, because Linux gives such a right for a folder and not for its
//! name. So the person looks at the new one, and keeps files out of that one only.

use std::fs::{self, File, FileTimes};
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use os_core::{OsError, fill, tr};

use super::folder::{FILES, failed, is_built};
use crate::effects::confine;
use crate::effects::copies::Look;

/// It is there while no agent works on the copy.
const SETTLED: &str = "settled";
const NEW: &str = "new-files";
const OLD: &str = "old-files";
/// So that no agent begins to work on a copy while it is being moved.
static ONE_BY_ONE: Mutex<()> = Mutex::new(());

/// Moves the copy in the folder of a branch out of reach, unless that is done. This can take a while. Only the end of
/// the work may do it, because it takes the folder away under whoever works there.
pub fn settle(folder: &Path) -> Result<(), OsError> {
    let _guard = ONE_BY_ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if is_settled(folder) {
        return Ok(());
    }
    let (files, new, old) = (folder.join(FILES), folder.join(NEW), folder.join(OLD));
    // SalmOS ended between the two steps below.
    if old.is_dir() && !files.exists() {
        fs::rename(&old, &files).map_err(failed)?;
    }
    remove(&new)?;
    remove(&old)?;
    copy_all(&files, &new)?;
    fs::rename(&files, &old).and_then(|()| fs::rename(&new, &files)).map_err(failed)?;
    // What still runs there can be in the way. Then it goes with the whole branch.
    let _ = fs::remove_dir_all(old);
    fs::write(folder.join(SETTLED), "").map_err(failed)
}

/// Whether nothing that an agent started can reach the files. On systems that confine no command, such a command could
/// change the person's own files too, so another folder would protect nothing.
pub fn is_settled(folder: &Path) -> bool {
    !confine::is_possible() || folder.join(SETTLED).exists()
}

/// An agent is about to work on the copy.
pub fn unsettle(folder: &Path) -> Result<(), OsError> {
    let _guard = ONE_BY_ONE.lock().unwrap_or_else(PoisonError::into_inner);
    match fs::remove_file(folder.join(SETTLED)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(error)),
        _ => Ok(()),
    }
}

fn remove(folder: &Path) -> Result<(), OsError> {
    if folder.exists() { fs::remove_dir_all(folder).map_err(failed) } else { Ok(()) }
}

fn copy_all(from: &Path, to: &Path) -> Result<(), OsError> {
    let look = Look::at(from)
        .ok_or_else(|| OsError::File(tr("the copy has too many files by now").into()))?;
    fs::create_dir_all(to).map_err(failed)?;
    let root = File::open(from).map_err(failed)?;
    for path in &look.folders {
        fs::create_dir_all(to.join(path)).map_err(failed)?;
    }
    // What Cargo built is large, and Cargo makes it again. Its mark stays, or the files of such a folder would look as if
    // they had been deleted.
    let is_copied =
        |path: &&String| !is_built(&look, path) || path.ends_with("target/CACHEDIR.TAG");
    for path in look.files.keys().filter(is_copied) {
        let copied = open(&root, from, path).and_then(|file| copy_file(file, &to.join(path)));
        match copied {
            // It would look as if the agent had deleted it.
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                let problem = tr("can't read `{path}`: {error}");
                return Err(OsError::File(fill(problem, &[("path", path), ("error", &error)])));
            }
            _ => {}
        }
    }
    copy_links(&look, from, to);
    Ok(())
}

/// Opens a file of the copy, and never one that a link leads to: somebody could put one there just now.
#[cfg(target_os = "linux")]
fn open(root: &File, from: &Path, path: &str) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};

    // Without waiting, in case it is a pipe by now.
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS;
    match openat2(root, path, flags, Mode::empty(), resolve) {
        // Before Linux 5.6, which can't confine anything either.
        Err(rustix::io::Errno::NOSYS) => File::open(from.join(path)),
        opened => Ok(opened?.into()),
    }
}

#[cfg(not(target_os = "linux"))]
fn open(_: &File, from: &Path, path: &str) -> io::Result<File> {
    File::open(from.join(path))
}

/// It keeps its time, because that tells whether it is still the same.
fn copy_file(mut from: File, to: &Path) -> io::Result<()> {
    let details = from.metadata()?;
    if !details.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut new = File::create_new(to)?;
    io::copy(&mut from, &mut new)?;
    new.set_times(FileTimes::new().set_modified(details.modified()?))?;
    new.set_permissions(details.permissions())
}

/// As they are, for an agent that goes on here. Nobody follows them when the person keeps the files.
#[cfg(unix)]
fn copy_links(look: &Look, from: &Path, to: &Path) {
    for path in &look.links {
        if let Ok(target) = fs::read_link(from.join(path)) {
            let _ = std::os::unix::fs::symlink(target, to.join(path));
        }
    }
}

#[cfg(not(unix))]
fn copy_links(_: &Look, _: &Path, _: &Path) {}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_somebody_put_there_just_now_is_not_followed() {
        let (copy, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(outside.path().join("a.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(outside.path(), copy.path().join("d")).unwrap();
        fs::write(copy.path().join("b.txt"), "mine").unwrap();
        let root = File::open(copy.path()).unwrap();
        assert!(open(&root, copy.path(), "d/a.txt").is_err());
        assert!(open(&root, copy.path(), "b.txt").is_ok());
    }
}

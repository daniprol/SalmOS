//! The end of an agent's work on a copy: all files go into a new folder, which nothing that it started can reach.
//!
//! A command can leave a program behind that hides from whoever ends it. It would still have the right to change the old
//! folder, also after the person looked at the changes, because Linux gives such a right for a folder and not for its
//! name. So the person looks at the new one, and keeps files out of that one only.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use os_core::{OsError, fill, tr};

use super::folder::{FILES, failed, is_built, look_at};
use crate::effects::copies::Look;
use crate::effects::{beneath, confine};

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
    let look = look_at(from)?;
    fs::create_dir_all(to).map_err(failed)?;
    for path in &look.folders {
        fs::create_dir_all(to.join(path)).map_err(failed)?;
    }
    // What Cargo built is large, and Cargo makes it again. Its mark stays, or the files of such a folder would look as if
    // they had been deleted.
    let is_copied =
        |path: &&String| !is_built(&look, path) || path.ends_with("target/CACHEDIR.TAG");
    for path in look.files.keys().filter(is_copied) {
        let copied = beneath::copy(from, Path::new(path), &to.join(path));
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

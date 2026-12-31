//! The folder of a branch, next to the workspace, so that no confined command of the workspace can reach it.
//!
//! | In `.SalmOS-copies/<id>/` | What it is |
//! | :-- | :-- |
//! | `branch.json` | [`os_core::Branch`] |
//! | `base.json` | [`Base`]: the person's files as they were when the copy was made |
//! | `files/` | The copy, where the agent works |
//! | `settled` | See [`super::settling`] |

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use os_core::{OsError, tr, tr_with};
use serde::{Deserialize, Serialize};

use crate::effects::Workspace;
use crate::effects::copies::{Look, copy, modified, nanoseconds, number_of};
use crate::effects::with_slashes;
use crate::permissions::paths::is_private;

const BASE: &str = "base.json";
pub(super) const FILES: &str = "files";
/// A larger file is left out. When everything together is larger than the second number, there is no copy.
const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// How often a file is copied again because somebody writes it just then.
const TRIES: usize = 3;
/// How many names of files that were left out people get to see.
const MAX_NAMES: usize = 20;
/// A file system may give two changes that follow each other the same time.
const SAME_MOMENT: Duration = Duration::from_millis(100);

/// Tells whether a file is still the same.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    size: u64,
    modified: u64,
    /// A number for the content of a file that was just written, because its time does not tell enough.
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<u64>,
}

/// What the person had when the copy was made.
#[derive(Default, Serialize, Deserialize)]
pub struct Base {
    pub files: BTreeMap<String, Stamp>,
    pub folders: BTreeSet<String>,
    left_out: BTreeSet<String>,
}

impl Base {
    pub fn load(folder: &Path) -> Result<Base, OsError> {
        Ok(serde_json::from_slice(&fs::read(folder.join(BASE)).map_err(failed)?)?)
    }

    /// Whether the file still is as it was, in the copy or in the workspace.
    pub fn is_same(&self, path: &str, workspace: &Workspace) -> bool {
        let Some(stamp) = self.files.get(path) else { return false };
        file_at(workspace, path).is_some_and(|details| {
            (stamp.size, stamp.modified) == (details.len(), modified(&details))
                && (stamp.content.is_none() || stamp.content == number_of(workspace.root(), path))
        })
    }

    /// Whether the copy has never had this file, so nothing can be said about it.
    pub fn is_left_out(&self, path: &str) -> bool {
        Path::new(path).ancestors().any(|it| self.left_out.contains(&*it.to_string_lossy()))
    }
}

/// What became of making a copy.
#[derive(Debug)]
pub struct Made {
    pub workspace: Workspace,
    /// The names of some files that are not in it, for people.
    pub left_out: Vec<String>,
}

/// Copies the workspace. This can take a while.
pub fn make(workspace: &Workspace, folder: &Path) -> Result<Made, OsError> {
    let root = workspace.root();
    let look = Look::at(root).ok_or_else(|| too_large(tr("it has too many files").into()))?;
    let is_copied = |path: &str, details: &Metadata| {
        details.len() <= MAX_FILE_BYTES && !is_private(path) && !is_built(&look, path)
    };
    let sizes = look.files.iter().filter(|(path, details)| is_copied(path, details));
    let bytes: u64 = sizes.map(|(_, details)| details.len()).sum();
    if bytes > MAX_BYTES {
        let size = format!("{:.1}", bytes as f64 / 1024_f64.powi(3));
        return Err(too_large(tr_with("it has {size} GB", &[("size", &size)])));
    }
    let to = folder.join(FILES);
    fs::create_dir_all(&to).map_err(failed)?;
    let is_readable = |path: &&String| !look.unreadable.contains(*path);
    let folders = look.folders.iter().filter(|path| !is_built(&look, path)).filter(is_readable);
    let left_out = look.unreadable.iter().filter(|path| !path.is_empty()).cloned().collect();
    let mut base = Base { folders: folders.cloned().collect(), left_out, ..Base::default() };
    for path in &base.folders {
        fs::create_dir_all(to.join(path)).map_err(failed)?;
    }
    for (path, details) in &look.files {
        let stamp = is_copied(path, details).then(|| copy_file(root, &to, path)).flatten();
        match stamp {
            Some(stamp) => drop(base.files.insert(path.clone(), stamp)),
            None => drop(base.left_out.insert(path.clone())),
        }
    }
    copy_links(&look, root, &to);
    fs::write(folder.join(BASE), serde_json::to_vec(&base)?).map_err(failed)?;
    let is_worth_a_word =
        |path: &&String| !path.split('/').any(|name| name == ".git") && !is_built(&look, path);
    let left_out = base.left_out.iter().filter(is_worth_a_word).take(MAX_NAMES).cloned().collect();
    Ok(Made { workspace: open(folder)?, left_out })
}

/// Whether something is in a folder where Cargo builds. Those are huge, and Cargo makes them again.
pub fn is_built(look: &Look, path: &str) -> bool {
    Path::new(path)
        .ancestors()
        .filter(|it| it.ends_with("target"))
        .any(|folder| look.files.contains_key(&format!("{}/CACHEDIR.TAG", with_slashes(folder))))
}

/// The copy in the folder of a branch.
pub fn open(folder: &Path) -> Result<Workspace, OsError> {
    Workspace::open(&folder.join(FILES))
}

/// Fails for nobody: a file that can't be copied is left out.
fn copy_file(root: &Path, to: &Path, path: &str) -> Option<Stamp> {
    let from = root.join(path);
    for _ in 0..TRIES {
        let details = from.symlink_metadata().ok()?;
        let (size, modified_at) = (details.len(), modified(&details));
        copy(root, path, &to.join(path)).ok()?;
        let now = from.symlink_metadata().ok()?;
        if now.is_file() && (now.len(), modified(&now)) == (size, modified_at) {
            let moment = SAME_MOMENT.as_nanos() as u64;
            let is_recent = modified_at + moment > nanoseconds(SystemTime::now());
            let content = is_recent.then(|| number_of(to, path)).flatten();
            return Some(Stamp { size, modified: modified_at, content });
        }
    }
    let _ = fs::remove_file(to.join(path));
    None
}

/// Links inside of the workspace, such as those of installed packages, lead to the same place in the
/// copy. All others are left out: they would lead out of it.
#[cfg(unix)]
fn copy_links(look: &Look, root: &Path, to: &Path) {
    for path in &look.links {
        let Ok(target) = fs::read_link(root.join(path)) else { continue };
        let is_inside = root.join(path).canonicalize().is_ok_and(|real| real.starts_with(root));
        if target.is_relative() && is_inside {
            let _ = std::os::unix::fs::symlink(target, to.join(path));
        }
    }
}

#[cfg(not(unix))]
fn copy_links(_: &Look, _: &Path, _: &Path) {}

/// Where the copies of a workspace are, such as `/home/ana/.SalmOS-copies`.
pub fn place(workspace: &Workspace) -> PathBuf {
    let root = workspace.root();
    let name = root.file_name().unwrap_or_default().to_string_lossy();
    root.with_file_name(format!(".{name}-copies"))
}

/// Everything in the copy. A folder that can't be read is an error, because all files in it would look as if the agent had
/// deleted them.
pub fn look_at(files: &Path) -> Result<Look, OsError> {
    let look = Look::at(files)
        .ok_or_else(|| OsError::File(tr("the copy has too many files by now").into()))?;
    let Some(folder) = look.unreadable.first() else { return Ok(look) };
    let folder = if folder.is_empty() { "." } else { folder };
    let error = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    Err(OsError::File(tr_with(
        "can't read `{path}`: {error}",
        &[("path", &folder), ("error", &error)],
    )))
}

/// The file at a path of the workspace, and nothing for a folder, a link or an empty place.
pub fn file_at(workspace: &Workspace, path: &str) -> Option<Metadata> {
    let details = workspace.root().join(path).symlink_metadata().ok()?;
    details.is_file().then_some(details)
}

fn too_large(why: String) -> OsError {
    OsError::File(tr_with("your folder is too large for a copy: {why}", &[("why", &why)]))
}

pub fn failed(error: std::io::Error) -> OsError {
    OsError::File(tr_with("the copy did not work: {error}", &[("error", &error)]))
}

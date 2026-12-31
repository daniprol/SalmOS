//! Copies of the files that a shell command changes, so that undo can bring them back.
//!
//! Nobody knows what a command will do. So every file gets a copy in the trash before it runs, and
//! only the copies of the files that changed are kept. This is for commands that the person did not
//! write, and it works on a background thread. `swap` is the undo and redo.

mod swap;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use os_core::{ChangeKind, FileSwap, FileVersion};

use super::beneath;
use super::with_slashes;
use super::workspace::{TRASH, Workspace, is_trash};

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
pub(crate) struct Look {
    pub files: BTreeMap<String, Metadata>,
    pub folders: BTreeSet<String>,
    pub links: BTreeSet<String>,
    /// Folders that can't be read. Nobody knows what is in them, so nothing in them is new or gone.
    pub unreadable: BTreeSet<String>,
}

/// The workspace as it was before a command.
pub struct Copies {
    root: PathBuf,
    trash: PathBuf,
    before: Look,
    began: SystemTime,
    /// Where the copies are.
    folder: PathBuf,
    copied: BTreeSet<String>,
}

impl Copies {
    /// `None` when there are too many files, or no place for copies that the command can't reach.
    pub fn new(workspace: &Workspace) -> Option<Copies> {
        let (root, trash) = (workspace.root(), workspace.trash());
        if trash.starts_with(root) {
            return None;
        }
        let before = Look::at(root)?;
        let began = SystemTime::now();
        let folder = trash.join(free_folder(trash, RUNNING)?);
        let (trash, copied) = (trash.into(), BTreeSet::new());
        let mut copies = Copies { root: root.into(), trash, before, began, folder, copied };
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
            if copy(root, path, &copies.folder.join(path)).is_ok() {
                copies.copied.insert(path.clone());
            }
        }
        Some(copies)
    }

    /// Compares the workspace with how it was. Returns what undo needs, unless nothing changed.
    pub fn finish(self) -> Option<ChangeKind> {
        let change = self.changes();
        // It only has copies of files that are still the same.
        let _ = fs::remove_dir_all(&self.folder);
        change
    }

    fn changes(&self) -> Option<ChangeKind> {
        let Some(now) = Look::at(&self.root) else { return Some(no_copies()) };
        let before = &self.before;
        let paths: BTreeSet<&String> = before.files.keys().chain(now.files.keys()).collect();
        let (unknown, known): (Vec<_>, Vec<_>) =
            paths.into_iter().partition(|path| before.is_unknown(path) || now.is_unknown(path));
        let changed: Vec<&String> =
            known.into_iter().filter(|path| self.has_changed(path, &now)).collect();
        // Only what a command closed is worth a word.
        let mut missed: Vec<String> =
            unknown.into_iter().filter(|path| !before.is_unknown(path)).cloned().collect();
        if changed.is_empty() && missed.is_empty() {
            return None;
        }
        let Some(kept) = free_folder(&self.trash, "command") else { return Some(no_copies()) };
        let mut files = Vec::new();
        for path in changed {
            let old = self.trash.join(&kept).join("before").join(path);
            let is_kept = self.copied.contains(path) && move_file(&self.folder.join(path), &old);
            if before.files.contains_key(path) && !is_kept {
                missed.push(path.clone());
                continue;
            }
            let before = is_kept.then(|| fs::metadata(&old).ok()).flatten();
            let version = |details: &Metadata, root: &Path, is_at: &str, side: &str| {
                version_of(details, root, is_at, format!("{TRASH}/{kept}/{side}/{path}"))
            };
            let is_at = format!("{kept}/before/{path}");
            let before = before.map(|details| version(&details, &self.trash, &is_at, "before"));
            let after = now.files.get(path);
            let after = after.map(|details| version(details, &self.root, path, "after"));
            files.push(FileSwap { path: path.clone(), before, after });
        }
        let is_known = |it: &&String| !before.is_unknown(it) && !now.is_unknown(it);
        let made_folders = now.folders.difference(&before.folders).filter(is_known);
        let gone_folders = before.folders.difference(&now.folders).filter(is_known);
        let (made_folders, gone_folders) =
            (made_folders.cloned().collect(), gone_folders.cloned().collect());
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
        recently
            && self.copied.contains(path)
            && number_of(&self.folder, path) != number_of(&self.root, path)
    }
}

/// What the history says when nobody knows what a command changed. Undo can't take it back.
pub fn no_copies() -> ChangeKind {
    let (made_folders, gone_folders) = (Vec::new(), Vec::new());
    ChangeKind::FilesChanged { files: Vec::new(), missed: Vec::new(), made_folders, gone_folders }
}

/// A file as it is now at `path` in the folder `root`, for the history. `kept` is its place in the trash.
pub(crate) fn version_of(details: &Metadata, root: &Path, path: &str, kept: String) -> FileVersion {
    let (size, modified) = (details.len(), modified(details));
    FileVersion { size, modified, content: number_of(root, path), kept }
}

impl Look {
    /// Looks at everything in a folder but the trash. `None` when it is too much.
    pub fn at(root: &Path) -> Option<Look> {
        let mut look = Look::default();
        look.add_folder(root, "")?;
        Some(look)
    }

    /// Adds what is in a folder, without following links.
    fn add_folder(&mut self, root: &Path, folder: &str) -> Option<()> {
        let entries = match beneath::entries(root, Path::new(folder)) {
            Ok(entries) => entries,
            // Something else took it away just now.
            Err(error) if error.kind() == ErrorKind::NotFound => return Some(()),
            Err(_) => {
                self.unreadable.insert(folder.into());
                return Some(());
            }
        };
        for (name, details) in entries {
            let Ok(name) = name.into_string() else { continue };
            if folder.is_empty() && is_trash(&name) {
                continue;
            }
            let path = if folder.is_empty() { name } else { format!("{folder}/{name}") };
            if details.is_dir() {
                self.add_folder(root, &path)?;
                self.folders.insert(path);
            } else if details.is_file() {
                self.files.insert(path, details);
            } else if details.is_symlink() {
                self.links.insert(path);
            }
        }
        (self.files.len() + self.folders.len() <= MAX_FILES).then_some(())
    }

    /// Whether something is in a folder that can't be read, or would be. The folder itself is known.
    pub fn is_unknown(&self, path: &str) -> bool {
        let mut around = Path::new(path).ancestors().skip(1);
        around.any(|it| self.unreadable.contains(&*with_slashes(it)))
    }
}

/// The paths that a change is about.
pub fn paths(change: &ChangeKind) -> Vec<&String> {
    match change {
        ChangeKind::FileWritten { path, .. }
        | ChangeKind::Edited { path, .. }
        | ChangeKind::FileTrashed { path, .. }
        | ChangeKind::PathMade { path, .. } => vec![path],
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

/// Makes a new folder in the trash, such as `command-1`.
pub(crate) fn free_folder(trash: &Path, name: &str) -> Option<String> {
    fs::create_dir_all(trash).ok()?;
    (1..).map(|number| format!("{name}-{number}")).find_map(|folder| {
        match fs::create_dir(trash.join(&folder)) {
            Ok(()) => Some(Some(folder)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(_) => Some(None),
        }
    })?
}

/// Copies the file at `path` in the folder `root` to a place that no command can reach. The copy keeps the time, so that a
/// file that comes back has its old one.
pub(crate) fn copy(root: &Path, path: &str, to: &Path) -> std::io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    beneath::copy(root, Path::new(path), to)
}

fn move_file(from: &Path, to: &Path) -> bool {
    let folder = to.parent().map_or(Ok(()), fs::create_dir_all);
    folder.and_then(|()| fs::rename(from, to)).is_ok()
}

/// Nanoseconds since 1970. 0 on a disk that does not know.
pub(crate) fn modified(details: &Metadata) -> u64 {
    details.modified().map_or(0, nanoseconds)
}

pub(crate) fn nanoseconds(at: SystemTime) -> u64 {
    let since = at.duration_since(UNIX_EPOCH).ok();
    since.and_then(|since| u64::try_from(since.as_nanos()).ok()).unwrap_or(0)
}

/// A number for what is in a file (FNV-1a). It stays the same in every version of SalmOS, because
/// the history stores it. `None` for a file that can't be read.
pub(crate) fn number_of(root: &Path, path: &str) -> Option<u64> {
    let mut file = BufReader::new(beneath::open(root, Path::new(path)).ok()?);
    let mut number = 0xcbf2_9ce4_8422_2325_u64;
    loop {
        let bytes = file.fill_buf().ok()?;
        if bytes.is_empty() {
            return Some(number);
        }
        for byte in bytes {
            number = (number ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
        let read = bytes.len();
        file.consume(read);
    }
}

#[cfg(test)]
mod tests;

//! How a path from an app or an agent becomes a full path. Everything that reaches a file goes
//! through [`Workspace::find`], and so nothing leaves the folder: not with `..`, not with a
//! whole path, and not through a symbolic link. [`Workspace::find_file`] also keeps the trash out of
//! reach.
//!
//! What a path leads to can change right after that. So whoever opens, changes or moves something gets a
//! [`Place`], whose folder is held open, or an open file. A full path is only good to look whether something is there, and for
//! other programs.
//!
//! | Method | Leads to |
//! | :-- | :-- |
//! | [`Workspace::inside`] | What has this name, which can be a link. The trash is fine |
//! | [`Workspace::resolve`] | The same without the trash |
//! | [`Workspace::target`] | What a link leads to, for reading and writing. Without the trash |

use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use os_core::{OsError, to_translate, tr, tr_with};

use super::{TRASH, Workspace, file_error, names};
use crate::effects::beneath::{self, Place};
use crate::effects::confine;
use crate::effects::copies::number_of;

/// For Windows, where the words of a model or a habit of a person can differ from this.
const HINT: &str =
    to_translate("Write it from the workspace and with `/`, such as `notes/ideas.txt`");

impl Workspace {
    /// The full path of something in the workspace or the trash, which may not exist yet.
    fn find(&self, path: &str) -> Result<PathBuf, OsError> {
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

    /// Like [`Workspace::find`], but the trash is out of reach too.
    pub(crate) fn find_file(&self, path: &str) -> Result<PathBuf, OsError> {
        let full = self.find(path)?;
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

    pub(crate) fn inside(&self, path: &str) -> Result<Place, OsError> {
        let full = self.find(path)?;
        self.hold(&full).map_err(|error| cant_open(path, error))
    }

    pub(crate) fn resolve(&self, path: &str) -> Result<Place, OsError> {
        let full = self.find_file(path)?;
        self.hold(&full).map_err(|error| cant_open(path, error))
    }

    pub(crate) fn target(&self, path: &str) -> Result<Place, OsError> {
        let full = self.find_file(path)?;
        // What isn't there yet has no link at its end.
        let real = full.canonicalize().map(names::plain).unwrap_or(full);
        self.hold(&real).map_err(|error| cant_open(path, error))
    }

    /// Opens the file that a path leads to, to read it. `None` when there is nothing.
    pub(super) fn open_file(&self, path: &str) -> Result<Option<File>, OsError> {
        let full = self.find(path)?;
        if !is_present(&full) {
            return Ok(None);
        }
        let failed = |error| file_error(tr("can't read `{path}`: {error}"), &path, error);
        if !fs::metadata(&full).map_err(failed)?.is_file() {
            return Err(OsError::File(tr_with("`{path}` is not a file", &[("path", &path)])));
        }
        let (folder, inner) = self.real_spot(&full).map_err(failed)?;
        beneath::open(folder, &inner).map(Some).map_err(failed)
    }

    /// Makes the folders around something, as far as they are missing.
    pub(super) fn make_around(&self, path: &str) -> io::Result<()> {
        let full = self.find(path).map_err(io::Error::other)?;
        self.make_folders(full.parent().unwrap_or(&self.root))
    }

    /// Makes a folder and those around it, as far as they are missing. The path is a full one from [`Workspace::find`].
    pub(super) fn make_folders(&self, full: &Path) -> io::Result<()> {
        let missing: Vec<&Path> = full.ancestors().take_while(|it| !is_present(it)).collect();
        for folder in missing.into_iter().rev() {
            match fs::create_dir(self.hold(folder)?) {
                Err(error) if error.kind() != io::ErrorKind::AlreadyExists => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }

    /// The same for a path that may be anywhere in the workspace or the trash.
    pub(crate) fn make_folder_again(&self, path: &str) -> io::Result<()> {
        self.make_folders(&self.find(path).map_err(io::Error::other)?)
    }

    /// The number for what is in a file, see [`number_of`]. `None` for a link.
    pub(crate) fn number_of(&self, path: &str) -> Option<u64> {
        let full = self.find(path).ok()?;
        let (folder, inner) = self.spot(&full).ok()?;
        number_of(folder, inner.to_str()?)
    }

    /// Holds the folder around a full path.
    fn hold(&self, full: &Path) -> io::Result<Place> {
        if !confine::is_possible() {
            return Ok(Place::plain(full.into()));
        }
        let (folder, inner) = self.spot(full)?;
        beneath::hold(folder, &inner)
    }

    /// Where the name of something is: the folder of the workspace or the trash, and the path from there without a link
    /// around the name.
    pub(super) fn spot(&self, full: &Path) -> io::Result<(&Path, PathBuf)> {
        let (Some(around), Some(name)) = (full.parent(), full.file_name()) else {
            return self.real_spot(full);
        };
        if full == self.root || full == self.trash {
            return self.real_spot(full);
        }
        let (folder, inner) = self.real_spot(around)?;
        Ok((folder, inner.join(name)))
    }

    /// The same for what a link leads to. A folder that isn't there yet stays as it is.
    pub(crate) fn real_spot(&self, full: &Path) -> io::Result<(&Path, PathBuf)> {
        let is_in_trash = full.starts_with(&self.trash) && !self.trash.starts_with(&self.root);
        let folder = if is_in_trash { &self.trash } else { &self.root };
        let real = match full.canonicalize() {
            Ok(real) => names::plain(real),
            Err(error) if beneath::is_missing(&error) => full.into(),
            Err(error) => return Err(error),
        };
        let inner = real.strip_prefix(folder).map_err(|_| io::ErrorKind::PermissionDenied)?;
        Ok((folder, inner.into()))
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
        let full = self.find_file(path).ok()?;
        let exists = full.ancestors().find(|part| is_present(part))?;
        let real = deepest_real_path(&full)?.join(full.strip_prefix(exists).ok()?);
        Some(names::with_slashes(real.strip_prefix(&self.root).ok()?))
    }
}

fn cant_open(path: &str, error: io::Error) -> OsError {
    file_error(tr("can't open `{path}`: {error}"), &path, error)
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
pub(in crate::effects) fn is_trash(name: &str) -> bool {
    name.eq_ignore_ascii_case(TRASH)
}

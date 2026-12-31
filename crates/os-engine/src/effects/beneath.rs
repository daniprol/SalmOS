//! Opens files of the workspace so that nothing can lead SalmOS out of it in between.
//!
//! SalmOS has all rights of the person, and a confined command has not. A program that such a command started could put a
//! link in the place of a folder just after SalmOS looked where a path leads. So the folder is opened first, in a way that follows
//! no link, and everything else happens in this open folder, wherever its name leads by then.
//!
//! All paths here are from `root`, without any link in them: whoever follows the links of the person does it before, see
//! [`super::workspace`]. Only Linux has a call for this. Elsewhere a path is just a path, because nothing confines a command there, and
//! then it can change all files of the person by itself.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// The path of something in a folder that is held open. It is only for this program, and only until this is gone. The
/// last name of it can still become a link, which [`open`] refuses and [`fs::rename`], [`fs::remove_file`] and
/// [`File::create_new`] don't follow.
#[derive(Debug)]
pub(crate) struct Place {
    path: PathBuf,
    _folder: Option<File>,
}

impl Place {
    /// Without holding anything.
    pub fn plain(path: PathBuf) -> Self {
        Place { path, _folder: None }
    }
}

impl std::ops::Deref for Place {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for Place {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

/// Whether nothing is there, or a file where a folder would be.
pub(crate) fn is_missing(error: &io::Error) -> bool {
    matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
}

/// Holds the folder around something, which may not exist itself.
pub(crate) fn hold(root: &Path, path: &Path) -> io::Result<Place> {
    let Some(name) = path.file_name() else { return folder(root, path) };
    let around = folder(root, path.parent().unwrap_or(Path::new("")))?;
    Ok(Place { path: around.path.join(name), _folder: around._folder })
}

/// Holds a folder, to look into it.
pub(crate) fn folder(root: &Path, path: &Path) -> io::Result<Place> {
    system::folder(root, path)
}

/// Holds a file, so that somebody else can open it by the path of this.
pub(crate) fn file(root: &Path, path: &Path) -> io::Result<Place> {
    system::file(root, path)
}

/// Opens a file to read it.
pub(crate) fn open(root: &Path, path: &Path) -> io::Result<File> {
    let file = system::open(root, path)?;
    // A pipe would never end.
    if file.metadata()?.is_file() { Ok(file) } else { Err(ErrorKind::InvalidInput.into()) }
}

/// The options to open a file at a [`Place`] for writing.
pub(crate) fn to_write() -> OpenOptions {
    let mut options = File::options();
    options.write(true);
    #[cfg(target_os = "linux")]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    options
}

/// Copies a file to a full path, which can be that of a [`Place`]. The copy keeps the time, which tells whether it is still
/// the same, and the rights.
pub(crate) fn copy(root: &Path, path: &Path, to: &Path) -> io::Result<()> {
    system::copy(root, path, to)
}

#[cfg(target_os = "linux")]
mod system {
    use std::fs::FileTimes;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;

    use rustix::fs::{Mode, OFlags, ResolveFlags, openat2};

    use super::*;
    use crate::effects::confine;

    /// Nothing is ever there.
    const NOWHERE: &str = "/proc/self/nowhere";

    pub fn folder(root: &Path, path: &Path) -> io::Result<Place> {
        if !confine::is_possible() {
            return Ok(Place::plain(root.join(path)));
        }
        match open_with(root, path, OFlags::PATH | OFlags::DIRECTORY) {
            // With the point it is the folder, and not the link to it.
            Ok(folder) => Ok(Place { path: held(&folder).join("."), _folder: Some(folder) }),
            // Somebody could make it just now, as a link.
            Err(error) if is_missing(&error) => Ok(Place::plain(NOWHERE.into())),
            Err(error) => Err(error),
        }
    }

    pub fn file(root: &Path, path: &Path) -> io::Result<Place> {
        if !confine::is_possible() {
            return Ok(Place::plain(root.join(path)));
        }
        let file = open_with(root, path, OFlags::PATH)?;
        Ok(Place { path: held(&file), _folder: Some(file) })
    }

    pub fn open(root: &Path, path: &Path) -> io::Result<File> {
        if !confine::is_possible() {
            return File::open(root.join(path));
        }
        // Without waiting, in case it is a pipe by now.
        open_with(root, path, OFlags::RDONLY | OFlags::NONBLOCK)
    }

    pub fn copy(root: &Path, path: &Path, to: &Path) -> io::Result<()> {
        let mut from = super::open(root, path)?;
        let details = from.metadata()?;
        let mut to = to_write().create(true).truncate(true).open(to)?;
        io::copy(&mut from, &mut to)?;
        // Not every disk knows times.
        let _ = to.set_times(FileTimes::new().set_modified(details.modified()?));
        to.set_permissions(details.permissions())
    }

    fn open_with(root: &Path, path: &Path, flags: OFlags) -> io::Result<File> {
        // This needs no right to see what is in it.
        let root = File::options().read(true).custom_flags(libc::O_PATH).open(root)?;
        let path = if path.as_os_str().is_empty() { Path::new(".") } else { path };
        let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS;
        Ok(openat2(root, path, flags | OFlags::CLOEXEC, Mode::empty(), resolve)?.into())
    }

    /// Linux has a path for everything that a program holds open.
    fn held(file: &File) -> PathBuf {
        format!("/proc/self/fd/{}", file.as_raw_fd()).into()
    }
}

#[cfg(not(target_os = "linux"))]
mod system {
    use super::*;

    pub fn folder(root: &Path, path: &Path) -> io::Result<Place> {
        Ok(Place::plain(root.join(path)))
    }

    pub fn file(root: &Path, path: &Path) -> io::Result<Place> {
        folder(root, path)
    }

    pub fn open(root: &Path, path: &Path) -> io::Result<File> {
        File::open(root.join(path))
    }

    /// The system knows best how to copy a file, and what else belongs to it.
    pub fn copy(root: &Path, path: &Path, to: &Path) -> io::Result<()> {
        let from = root.join(path);
        fs::copy(&from, to)?;
        // A file that is read-only gets the time of the copy.
        if let Ok(file) = to_write().open(to) {
            let _ = file.set_modified(fs::metadata(from)?.modified()?);
        }
        Ok(())
    }
}

/// The names in a folder with what they are, without following links. What can't be read is an error, because a file that is
/// left out would look as if it was gone.
pub(crate) fn entries(
    root: &Path,
    path: &Path,
) -> io::Result<Vec<(std::ffi::OsString, fs::Metadata)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder(root, path)?)? {
        let entry = entry?;
        match entry.metadata() {
            Ok(details) => entries.push((entry.file_name(), details)),
            // It is gone since.
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(entries)
}

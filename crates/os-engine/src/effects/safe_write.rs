//! Writes a file so that nobody ever sees half of it: the new text goes into a second file next to
//! it, which then takes its place. When the disk is full or the power goes out, the old text is
//! still there.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use super::beneath::to_write;

pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    // The file behind a link changes, and not the link.
    replace(&path.canonicalize().unwrap_or_else(|_| path.into()), content)
}

/// The same for a path that is no link. It can be that of a [`super::beneath::Place`].
pub fn replace(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    // A file that must not be written says so here. Replacing it would work all the same.
    let permissions = match to_write().open(path) {
        Ok(old) => Some(old.metadata()?.permissions()),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let new = path.with_file_name(format!(".{name}.salmos-new"));
    // Left over from a crash.
    let _ = fs::remove_file(&new);
    let written = File::create_new(&new).and_then(|mut file| {
        file.write_all(content.as_ref())?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        fs::rename(&new, path)
    });
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_leaves_the_old_text() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "years of work").unwrap();
        // The second file can't be made where a folder is, as if the disk were full.
        fs::create_dir(folder.path().join(".a.txt.salmos-new")).unwrap();
        assert!(write(&path, "new").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "years of work");
    }

    #[cfg(unix)]
    #[test]
    fn permissions_and_links_stay() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let folder = tempfile::tempdir().unwrap();
        let (path, link) = (folder.path().join("run.sh"), folder.path().join("link"));
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();
        symlink(&path, &link).unwrap();
        write(&link, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o750);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 2, "nothing is left over");
    }
}

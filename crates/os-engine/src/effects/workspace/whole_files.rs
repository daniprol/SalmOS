//! Files of any kind that come from a letter or go into one, as they are.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;

use os_core::{MailFile, OsError, tr, tr_with};

use super::{Workspace, file_error};

/// Most mail servers refuse a letter that is larger than this with all of its files.
const MAX_TO_SEND: u64 = 25 * 1024 * 1024;
/// How many files with the same name can be in the folder.
const MAX_NUMBER: usize = 1000;

impl Workspace {
    pub(crate) fn file_to_send(&self, path: &str) -> Result<MailFile, OsError> {
        let mut file = self.existing_file(path)?;
        let failed = |error| file_error(tr("can't read `{path}`: {error}"), &path, error);
        if file.metadata().map_err(failed)?.len() > MAX_TO_SEND {
            return Err(OsError::File(tr_with(
                "`{path}` is larger than 25 MB, and most mail servers refuse that",
                &[("path", &path)],
            )));
        }
        let name = Path::new(path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(failed)?;
        Ok(MailFile { name, bytes })
    }

    /// Writes a file into a folder, which it makes if needed, and returns its path. When there is one with
    /// this name, the new one gets a number: `plan-2.pdf`.
    pub(crate) fn keep_new(&self, folder: &str, file: &MailFile) -> Result<String, OsError> {
        let name = Path::new(&file.name);
        let stem = name.file_stem().unwrap_or_default().to_string_lossy();
        let end = name.extension().map(|end| format!(".{}", end.to_string_lossy()));
        let end = end.unwrap_or_default();
        for number in 1..MAX_NUMBER {
            let number = if number == 1 { String::new() } else { format!("-{number}") };
            let path = format!("{folder}/{stem}{number}{end}");
            let failed = |error| file_error(tr("can't write `{path}`: {error}"), &path, error);
            self.find_file(&path)?;
            self.make_around(&path).map_err(failed)?;
            // Never writes over anything, also not when something else makes this file right now.
            match File::create_new(self.resolve(&path)?) {
                Ok(mut new) => {
                    new.write_all(&file.bytes).map_err(failed)?;
                    return Ok(path);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(failed(error)),
            }
        }
        Err(OsError::File(tr_with("`{path}` already exists", &[("path", &file.name)])))
    }

    /// Writes a file to exactly this path. Fails when there is something already.
    pub(crate) fn keep_at(&self, path: &str, bytes: &[u8]) -> Result<(), OsError> {
        self.new_file(path)?;
        let failed = |error| file_error(tr("can't write `{path}`: {error}"), &path, error);
        self.make_around(path).map_err(failed)?;
        File::create_new(self.resolve(path)?)
            .and_then(|mut new| new.write_all(bytes))
            .map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_never_takes_the_place_of_another_one() {
        let folder = tempfile::tempdir().unwrap();
        let workspace = Workspace::without_shell(folder.path()).unwrap();
        let file = MailFile { name: "plan.pdf".into(), bytes: vec![0, 159, 146, 150] };
        let paths = [0, 1].map(|_| workspace.keep_new("Downloads", &file).unwrap());
        assert_eq!(paths, ["Downloads/plan.pdf", "Downloads/plan-2.pdf"]);
        assert_eq!(workspace.file_to_send(&paths[1]).unwrap().bytes, file.bytes);
        let outside = MailFile { name: "../../plan.pdf".into(), ..file };
        assert!(workspace.keep_new("Downloads", &outside).unwrap().starts_with("Downloads/"));
    }

    #[test]
    fn a_file_outside_of_the_workspace_is_never_sent() {
        let folder = tempfile::tempdir().unwrap();
        let workspace = Workspace::without_shell(folder.path()).unwrap();
        for path in ["../secret.txt", "/etc/passwd", ".trash/old.txt"] {
            assert!(workspace.file_to_send(path).is_err(), "{path}");
        }
    }
}

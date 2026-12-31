//! Copies of files from the computer around the workspace. Only a person brings them, see [`crate::taking`].

use std::fs;
use std::path::Path;

use os_core::{ChangeKind, Handed, OsError, tr, tr_with};

use super::making::remove;
use super::names::{are_ordinary, plain, with_slashes};
use super::{Workspace, file_error};

/// Where the copies go.
#[derive(Debug, Clone)]
pub struct Destination {
    pub folder: String,
    /// A file that is in one of these folders already stays there, because its app can use it. The whole
    /// workspace is the empty one.
    pub reach: Vec<String>,
    /// The name for a picture that has none.
    pub picture: String,
}

/// Something that is in the workspace now.
#[derive(Debug, Clone, PartialEq)]
pub struct Brought {
    pub path: String,
    /// What the history has to know. Without any change, the file was there before.
    pub change: Option<ChangeKind>,
    pub made_folder: Option<String>,
}

impl Workspace {
    /// Brings all of them or none.
    pub fn bring(&self, files: &[Handed], to: &Destination) -> Result<Vec<Brought>, OsError> {
        let mut all: Vec<Brought> = Vec::new();
        for file in files {
            match self.bring_one(file, to) {
                Ok(brought) => all.push(brought),
                Err(error) => {
                    for copy in all.iter().filter(|it| it.change.is_some()) {
                        let _ = remove(&self.resolve(&copy.path)?);
                    }
                    return Err(error);
                }
            }
        }
        Ok(all)
    }

    fn bring_one(&self, file: &Handed, to: &Destination) -> Result<Brought, OsError> {
        let in_folder = |name: &str| match to.folder.as_str() {
            "" | "." => name.to_string(),
            folder => format!("{folder}/{name}"),
        };
        let path = match file {
            Handed::Path(path) => path,
            Handed::Picture(bytes) => {
                let path = in_folder(&to.picture);
                let made_folder = self.missing_folder(&path);
                let (path, change) = self.make_file(&path, bytes)?;
                return Ok(Brought { path, change: Some(change), made_folder });
            }
        };
        let shown = path.to_string_lossy();
        let failed = |error| file_error(tr("can't copy `{path}`: {error}"), &shown, error);
        // The person means what a link leads to, and not the link.
        let source = fs::canonicalize(path).map(plain).map_err(failed)?;
        if let Some(path) = self.is_here(&source, to) {
            return Ok(Brought { path, change: None, made_folder: None });
        }
        let name = path.file_name().or(source.file_name()).unwrap_or_default().to_string_lossy();
        if name.is_empty() || (cfg!(windows) && !are_ordinary(&name)) {
            return Err(failed(std::io::Error::from(std::io::ErrorKind::InvalidInput)));
        }
        let wanted = in_folder(&name);
        if self.find_file(&wanted)?.starts_with(&source) {
            return Err(OsError::File(tr_with(
                "`{path}` can't be copied into itself",
                &[("path", &shown)],
            )));
        }
        let made_folder = self.missing_folder(&wanted);
        let copy = self.take_free_name(&wanted, source.is_dir())?;
        let around = source.parent().unwrap_or(&source);
        let inner = source.strip_prefix(around).unwrap_or(&source);
        if let Err(error) = self.fill(&copy, around, inner) {
            // Half a copy is of no use, and nobody has seen it yet.
            let _ = remove(&self.resolve(&copy)?);
            return Err(failed(error));
        }
        let change = ChangeKind::PathMade { path: copy.clone(), kept: None };
        Ok(Brought { path: copy, change: Some(change), made_folder })
    }

    /// The path of a file that needs no copy.
    fn is_here(&self, source: &Path, to: &Destination) -> Option<String> {
        let path = with_slashes(source.strip_prefix(self.root()).ok()?);
        if path.is_empty() || self.find_file(&path).is_err() {
            return None;
        }
        let around = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let is_there = around == to.folder || (around.is_empty() && to.folder == ".");
        let is_in = |folder: &String| Path::new(&path).starts_with(folder);
        (is_there || to.reach.iter().any(is_in)).then_some(path)
    }
}

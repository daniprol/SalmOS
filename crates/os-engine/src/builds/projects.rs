//! The builds, and the folder where they are kept. It is outside of the workspace, so that no app and
//! no agent can reach it with its usual tools.

use std::path::PathBuf;

use os_core::{Build, OsError};

use super::code::Files;

/// One build with its code.
#[derive(Debug, Clone, PartialEq)]
pub struct Project {
    pub build: Build,
    pub files: Files,
}

pub struct Projects {
    _folder: PathBuf,
    /// The latest first.
    list: Vec<Project>,
}

impl Projects {
    pub fn open(folder: PathBuf) -> Self {
        Projects { _folder: folder, list: Vec::new() }
    }

    pub fn get(&self, id: &str) -> Result<&Project, OsError> {
        let project = self.list.iter().find(|project| project.build.id == id);
        project.ok_or_else(|| OsError::Invalid(format!("there is no build `{id}`")))
    }
}

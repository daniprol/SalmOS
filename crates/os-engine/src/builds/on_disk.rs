//! The folder of a build. It is outside of the workspace, so that no app and no agent can reach it with
//! its usual tools.
//!
//! | In the folder of a build | What it is |
//! | :-- | :-- |
//! | `build.json` | [`Build`]: all that the person can know about it |
//! | `code/` | Its files, with the paths that they have in [`Files`] |
//! | `trial/` | The practice files of the app while the person tries it |
//! | `checks/` | The practice files of the checks that run now |
//!
//! A removed build goes to `.trash/`, because removing it can't be undone. Nothing in SalmOS reads
//! what is there, but a person can get it back by hand.

use std::fs;
use std::path::Path;

use os_core::{Build, BuildState, tr};

use super::code::Files;
use super::paths::check_any_path;
use super::projects::{Project, after_work};
use crate::drawer::is_safe;

pub const RECORD: &str = "build.json";
pub const CODE: &str = "code";
pub const TRIAL: &str = "trial";
pub const CHECKS: &str = "checks";
pub const TRASH: &str = ".trash";

/// `None` when it is no build, or when something in it can't be read.
pub fn load(folder: &Path) -> Option<Project> {
    let id = folder.file_name()?.to_str().filter(|id| is_safe(id))?.to_string();
    let record = fs::read_to_string(folder.join(RECORD)).ok()?;
    let mut build = Build { id, ..serde_json::from_str(&record).ok()? };
    if build.state == BuildState::Working {
        build.state = after_work(&build, tr("a restart interrupted this"));
    }
    let mut files = Files::new();
    read_files(&folder.join(CODE), "", &mut files).ok()?;
    // Left over from a check that the end of the program interrupted.
    let _ = fs::remove_dir_all(folder.join(CHECKS));
    Some(Project::new(build, files))
}

/// Links and hidden files are not followed or read: no build has them.
fn read_files(folder: &Path, start: &str, files: &mut Files) -> std::io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = format!("{start}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            read_files(&entry.path(), &format!("{path}/"), files)?;
        } else if kind.is_file() && check_any_path(&path).is_ok() {
            files.insert(path, fs::read_to_string(entry.path())?);
        }
    }
    Ok(())
}

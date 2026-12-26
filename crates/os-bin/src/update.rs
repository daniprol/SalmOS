//! `salmos update`. The install script that came with the program does all of the work: it knows where to
//! download, checks the file, and puts the old program back when something fails.

use std::path::Path;
use std::process::{Command, ExitCode};

use os_core::OsError;

use crate::folders::Folders;

/// Changes the installed program to this version, or to the newest one for `latest`.
pub fn run(version: &str) -> Result<ExitCode, OsError> {
    let apps = Folders::new().bundled_apps;
    let folder = apps.as_deref().and_then(Path::parent).ok_or_else(|| {
        OsError::Invalid(
            "only an installed SalmOS can update itself. Get the newest code with `git pull`"
                .into(),
        )
    })?;
    let status = installer(folder, version)
        .status()
        .map_err(|error| OsError::File(format!("the update did not start: {error}")))?;
    Ok(if status.success() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

#[cfg(not(windows))]
fn installer(folder: &Path, version: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg(folder.join("install.sh")).args(["--version", version]);
    command
}

#[cfg(windows)]
fn installer(folder: &Path, version: &str) -> Command {
    // The old PowerShell doesn't know the long form of a path, `\\\\?\\C:\\`.
    let script = folder.join("install.ps1").to_string_lossy().replace(r"\\?\", "");
    let mut command = Command::new("powershell");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script])
        // It must not wait until this program is closed too.
        .args(["-Version", version, "-Updater", &std::process::id().to_string()]);
    command
}

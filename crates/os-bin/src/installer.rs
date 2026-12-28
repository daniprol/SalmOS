//! `salmos update` and `salmos uninstall`. The install script that came with the program does all of the work:
//! it asks the person, knows where to download, and puts the old program back when something fails.

use std::path::Path;
use std::process::{Command, ExitCode};

use os_core::OsError;

use crate::brains;
use crate::folders::Folders;
use crate::options::{Job, Options};

/// Runs the script for this job.
pub fn run(job: &Job) -> Result<ExitCode, OsError> {
    let apps = Folders::new().bundled_apps;
    let folder = apps.as_deref().and_then(Path::parent).ok_or_else(|| {
        OsError::Invalid(
            "only an installed SalmOS can do this. This one is not from the install script, so update it \
             with `git pull`, or delete its folder"
                .into(),
        )
    })?;
    let status = script(folder)
        .args(words(job, cfg!(windows)))
        .status()
        .map_err(|error| OsError::File(format!("the install script did not start: {error}")))?;
    Ok(if status.success() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// What the script gets. The one for PowerShell has other names for the same options.
fn words(job: &Job, powershell: bool) -> Vec<&str> {
    let named = |sh, ps1| if powershell { ps1 } else { sh };
    match job {
        Job::Update { version, yes } => {
            let mut words = vec![named("--version", "-Version"), version];
            words.extend(yes.then_some(named("--no-questions", "-NoQuestions")));
            words
        }
        Job::Uninstall { keep_files, delete_files } => {
            let mut words = vec![named("--uninstall", "-Uninstall")];
            words.extend(keep_files.then_some(named("--keep-files", "-KeepFiles")));
            words.extend(delete_files.then_some(named("--delete-files", "-DeleteFiles")));
            words
        }
        Job::ForgetKeys | Job::App(_) | Job::Mcp { .. } | Job::Skill(_) => Vec::new(),
    }
}

#[cfg(not(windows))]
fn script(folder: &Path) -> Command {
    let mut command = Command::new("sh");
    command.arg(folder.join("install.sh"));
    command
}

#[cfg(windows)]
fn script(folder: &Path) -> Command {
    // The old PowerShell doesn't know the long form of a path, `\\\\?\\C:\\`.
    let script = folder.join("install.ps1").to_string_lossy().replace(r"\\?\", "");
    let mut command = Command::new("powershell");
    command
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", &script])
        // It must not wait until this program is closed too.
        .args(["-Caller", &std::process::id().to_string()]);
    command
}

/// Removes all keys and passwords of SalmOS from this computer. The script can't reach the keyring, so it
/// calls this when the person deletes their files too.
pub fn forget_keys(options: &Options) -> Result<ExitCode, OsError> {
    let keys = brains::keys(options);
    for name in keys.names()? {
        keys.keep(&name, "")?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_scripts_get_the_same_options() {
        let update = |yes| Job::Update { version: "0.3.0".into(), yes };
        assert_eq!(words(&update(false), false), ["--version", "0.3.0"]);
        assert_eq!(words(&update(true), true), ["-Version", "0.3.0", "-NoQuestions"]);
        let uninstall = |keep_files, delete_files| Job::Uninstall { keep_files, delete_files };
        assert_eq!(words(&uninstall(false, false), false), ["--uninstall"]);
        assert_eq!(words(&uninstall(true, false), false), ["--uninstall", "--keep-files"]);
        assert_eq!(words(&uninstall(false, true), true), ["-Uninstall", "-DeleteFiles"]);
    }
}

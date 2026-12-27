//! What an app may do while it is tested or tried: work with files in a folder of its own. It can't
//! reach the person's files and outside services, run programs, ask the agent or control the desktop.

use std::path::Path;

use os_core::{Actor, App, Command, Mode, OsError, tr, tr_with};
use serde_json::json;

use super::code::{Files, samples};
use crate::effects::{Outcome, Workspace, files};
use crate::permissions::{Access, Attempt, Limits, Reach, Verdict, check};
use crate::search;

/// The most that one search finds, as on the desktop.
const MAX_FOUND_FILES: usize = 200;

/// The window of an app that is not installed. Its files are in the room, and nothing that happens in
/// it is in the history or comes back after a restart.
pub struct Trial {
    /// The id of the build.
    pub build: String,
    pub room: Room,
}

pub struct Room {
    workspace: Workspace,
}

impl Room {
    /// A folder with nothing in it but the samples of the build. What was there before is deleted.
    pub fn fresh(folder: &Path, build: &Files) -> Result<Room, OsError> {
        let failed = |error| OsError::File(format!("{}: {error}", folder.display()));
        if folder.exists() {
            std::fs::remove_dir_all(folder).map_err(failed)?;
        }
        let workspace = Workspace::without_shell(folder)?;
        for (path, text) in samples(build) {
            workspace.write(path, text)?;
        }
        Ok(Room { workspace })
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// Fails when the app has no capability for the command, as on the desktop. The person is asked
    /// nothing, because nothing here is theirs. Commands that go outside of the room are an error that
    /// says what the app would do once it is installed.
    ///
    /// Timers, errors and messages to the app itself are up to the caller: they are an error here.
    pub fn run(
        &self,
        window_id: &str,
        command: &Command,
        app: &dyn App,
    ) -> Result<Outcome, OsError> {
        let verdict = check(&Attempt {
            actor: &Actor::Human,
            window_id,
            command,
            capabilities: &app.capabilities(),
            code_was_patched: true,
            overwrites: false,
            // Only what is refused counts here.
            mode: Mode::Ask,
            has_foreign: false,
            is_for_person: true,
            reach: Reach::default(),
            limits: Limits::of(app, &self.workspace, command),
            stays_on_copy: false,
            is_expected: false,
            access: Access::Reads,
        });
        if let Verdict::Deny(reason) = verdict {
            return Err(OsError::Denied(reason));
        }
        let what = match command {
            Command::FindFiles { path, words } => {
                self.workspace.folder(path)?;
                let root = self.workspace.root();
                let found = search::files::find(root, path, words, MAX_FOUND_FILES);
                return Ok(Outcome {
                    msg_type: "files_found",
                    payload: json!({ "path": path, "words": words, "found": found }),
                    ..Outcome::default()
                });
            }
            Command::RunShell { .. } => tr("run commands"),
            Command::AskAgent { .. } => tr("ask the agent"),
            Command::Browse { .. }
            | Command::ReadPackage { .. }
            | Command::ReadUpdate { .. }
            | Command::Market { .. } => tr("use the web"),
            Command::UseService { .. } => tr("use outside services"),
            Command::Fetch { .. } => tr("get data from websites"),
            Command::Mail { .. } | Command::Copy { .. } => tr("use your mail"),
            Command::Chat { .. } | Command::AskPeople { .. } | Command::AnswerPerson { .. } => {
                tr("chat with other people")
            }
            Command::OpenPicture { .. } => tr("open pictures"),
            Command::Send { msg_type, .. } if !msg_type.starts_with("os.") => {
                tr("send messages to other windows")
            }
            Command::Send { .. }
            | Command::Schedule { .. }
            | Command::ReadChanges { .. }
            | Command::ReadBuild { .. }
            | Command::ReadBranch { .. }
            | Command::KeepBranch { .. }
            | Command::ReadTheme { .. } => tr("control the desktop"),
            _ => return files::carry_out(&self.workspace, command),
        };
        Err(OsError::Denied(tr_with(
            "an app can't {what} before it is installed",
            &[("what", &what)],
        )))
    }
}

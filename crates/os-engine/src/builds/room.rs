//! What an app may do while it is tested or tried: work with files in a folder of its own. It can't
//! reach the person's files and outside services, run programs, ask the agent or control the desktop.

use std::path::Path;

use os_core::{Actor, App, Command, Mode, OsError, tr, tr_with};

use super::code::{Files, samples};
use crate::effects::{Outcome, Workspace, compute_now, files};
use crate::permissions::{Access, Attempt, Limits, Reach, Verdict, check};
use crate::search;
use crate::spelling::dictionary_outcome;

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
        self.allows(&Actor::Human, window_id, command, app, Access::Reads)?;
        let what = match command {
            Command::Compute { files, input } => {
                return compute_now(app, &self.workspace, files, input.clone());
            }
            Command::FindFiles { path, words, every_line } => {
                self.workspace.folder(path)?;
                let root = self.workspace.root();
                return Ok(Outcome {
                    msg_type: "files_found",
                    payload: search::files::answer(root, path, words, *every_line),
                    ..Outcome::default()
                });
            }
            Command::Dictionary { language, .. } => {
                let language = language.unwrap_or_else(os_core::language::spoken);
                return Ok(dictionary_outcome(language, None));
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
            Command::OpenPath { .. } => tr("open other windows"),
            Command::ReadFolder { .. } | Command::FindSkills | Command::ReadSkill { .. } => {
                tr("use your skills")
            }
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

    /// The same rules, without doing anything. `actor` caused the command, and `access` is what it does with an
    /// outside service.
    pub fn allows(
        &self,
        actor: &Actor,
        window_id: &str,
        command: &Command,
        app: &dyn App,
        access: Access,
    ) -> Result<(), OsError> {
        let verdict = check(&Attempt {
            actor,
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
            access,
        });
        if let Verdict::Deny(reason) = verdict {
            return Err(OsError::Denied(reason));
        }
        Ok(())
    }
}

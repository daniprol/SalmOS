//! Carries out the commands that apps and agents return.
//!
//! Every command becomes a [`Request`] and passes the gate in [`crate::permissions`]. Then it
//! runs, now or on a background thread, and [`results`] reports what came of it: to the window as a
//! message, or to the agent that waits for it. Results come from [`Actor::System`], so what an
//! app does next because of a result gets no person's rights.

pub(crate) mod beneath;
mod chat;
mod computing;
pub(crate) mod confine;
pub(crate) mod copies;
mod execute;
pub(crate) mod files;
mod limits;
#[cfg(test)]
pub(crate) mod links;
mod mail;
mod mail_hints;
mod market;
pub(crate) mod paper;
pub(crate) mod pass_on;
mod picture;
mod programs;
mod reach;
mod request;
mod results;
pub(crate) mod safe_write;
mod shell;
pub(crate) mod space_files;
#[cfg(test)]
pub(crate) mod test_shell;
mod text_file;
mod touch;
mod web;
mod workspace;

use os_core::{Actor, Capability, Command, OsError};

use crate::branches::BRANCH_READ;
use crate::builds::staging::BUILD_READ;
use crate::documents::{DOCUMENT, DOCUMENT_OUTLINE};
use crate::drawer::updates::UPDATE_READ;
use crate::history::{HISTORY_CHANGED, in_the_past};
use crate::permissions::{Attempt, Verdict, changes_file, check};
use crate::question::refusal;
use crate::runtime::Runtime;
use crate::services::ANSWERED;
use crate::skills::{SKILL_READ, SKILLS_FOUND};

pub(crate) use chat::{CHAT_SAID, Chats, OPENED};
pub(crate) use computing::{COMPUTED, Computing, compute_now};
pub(crate) use copies::paths as changed_paths;
pub(crate) use files::file_read;
use limits::FETCHED;
pub(crate) use limits::site_in;
pub(crate) use mail::MAIL_ANSWERED;
use market::{APP_CHECKED, APP_PUBLISHED, APPS_FOUND};
pub use programs::Latest;
pub(crate) use programs::Program;
use programs::SHELL_OUTPUT;
pub(crate) use request::command_name;
pub use request::{Outcome, Request};
pub(crate) use results::files_changed;
pub use shell::NAME as SHELL_NAME;
pub(crate) use shell::environment;
pub(crate) use touch::Hands;
pub(crate) use web::PACKAGE_READ;
use web::{PAGE_LOADED, PAGE_PICTURE};
pub use workspace::Brought;
pub use workspace::Workspace;
pub(crate) use workspace::bin::{few_of, names_of};
pub(crate) use workspace::making::next_name;
pub(crate) use workspace::names::{are_ordinary, with_slashes};
pub(crate) use workspace::{Destination, Stamp};
pub(crate) use workspace::{TRASH, is_present};

/// News for a window that is not stored with the events: whoever wants it can have it again, and it
/// can be long, come often, or be private like the page of a mailbox.
pub(crate) const UNLOGGED: [&str; 23] = [
    DOCUMENT,
    DOCUMENT_OUTLINE,
    COMPUTED,
    SHELL_OUTPUT,
    CHANGES_READ,
    HISTORY_CHANGED,
    BUILD_READ,
    BRANCH_READ,
    ANSWERED,
    PACKAGE_READ,
    FETCHED,
    UPDATE_READ,
    SKILLS_FOUND,
    SKILL_READ,
    THEME_READ,
    PAGE_LOADED,
    PAGE_PICTURE,
    NEWS,
    MAIL_ANSWERED,
    CHAT_SAID,
    APPS_FOUND,
    APP_PUBLISHED,
    APP_CHECKED,
];
/// See [`JobResult::News`].
const NEWS: &str = "news";
const THEME_READ: &str = "theme_read";
const CHANGES_READ: &str = "changes_read";

/// Whether it reads or changes files, or could.
fn looks_at_files(command: &Command) -> bool {
    use Command::{EditDocument, FindFiles, OpenDocument, OpenPicture, ReadFile, RunShell};
    let reads = matches!(
        command,
        ReadFile { .. }
            | OpenPicture { .. }
            | Command::Compute { .. }
            | FindFiles { .. }
            | RunShell { .. }
            | Command::ReadBranch { .. }
            | Command::KeepBranch { .. }
            | Command::ReadChanges { .. }
            | Command::Mail { .. }
            | Command::Market { .. }
    );
    reads || changes_file(command) && !matches!(command, EditDocument { .. } | OpenDocument { .. })
}

/// Whether it changes the person's files on a background thread. Undo waits for that.
pub(crate) fn is_slow_change(command: &Command) -> bool {
    use Command::{CopyPath, ExportDocument, InsertPicture, KeepBranch};
    matches!(
        command,
        CopyPath { .. } | ExportDocument { .. } | InsertPicture { .. } | KeepBranch { .. }
    )
}

impl Runtime {
    /// The gate: runs the request, puts it before a person, or refuses it.
    pub(crate) fn submit(&mut self, mut request: Request, capabilities: &[Capability]) {
        // The agent's own tools have a ticket. All others are commands of the window's app.
        if request.ticket.is_none() && self.is_trial(&request.window_id) {
            return self.run_in_trial(request);
        }
        chat::sign(&mut request);
        if request.ticket.is_none()
            && let Err(error) =
                self.with_whole_paths(&mut request).and_then(|()| self.with_steps(&mut request))
        {
            return self.finish(request, Err(error));
        }
        let workspace = match self.workspace_of(&request) {
            Ok(workspace) => workspace,
            Err(error) => return self.finish(request, Err(error)),
        };
        let overwrites = matches!(&request.command,
            Command::WriteFile { path, .. } if workspace.exists(path));
        let reach = workspace.reach(&request.command);
        let limits = self.limits(&request);
        let foreign = self.foreign_for_agent(&request);
        let attempt = Attempt {
            actor: &request.actor,
            window_id: &request.window_id,
            command: &request.command,
            capabilities,
            code_was_patched: request.code_was_patched,
            overwrites,
            // As it is now, and not when the run began: the person can change it at any time.
            mode: self.harness.mode_of(request.run()),
            has_foreign: !foreign.is_empty(),
            is_for_person: request.is_for_person().unwrap_or_else(|| self.is_known(&request)),
            reach,
            limits,
            stays_on_copy: self.is_on_copy(&request) && self.stays_in_folder(&request.command),
            is_expected: self.is_expected(&request),
            access: self.access(&request),
        };
        let verdict = check(&attempt);
        // Without what the agent read from others, would it have been allowed?
        let asks_only_for_foreign =
            check(&Attempt { has_foreign: false, ..attempt }) == Verdict::Allow;
        match verdict {
            // The answer to a question is a decision of its own, so nothing is asked in vain.
            Verdict::Allow | Verdict::Ask if self.would_end_future(&request) => {
                self.refuse_in_the_past(request);
            }
            Verdict::Allow => {
                // Undo needs copies of the files that a command changes, unless the person wrote it.
                if let Command::RunShell { ask_first, network, .. } = &mut request.command {
                    *ask_first |= !request.actor.is_owner() && !reach.only_reads;
                    // Nobody was asked about it, and reading needs none.
                    *network &= !reach.only_reads;
                }
                self.execute(request);
            }
            Verdict::Ask if self.use_grant(&request) => {
                self.execute(Request { code_was_patched: false, ..request });
            }
            Verdict::Ask if self.is_refused(&request) => {
                self.report_failure(&request, &refusal());
            }
            Verdict::Ask => match self
                .workspace_of(&request)
                .and_then(|workspace| workspace.check(&request.command))
                .and_then(|()| self.check_schedule(&request.command))
                .and_then(|()| self.check_shortcuts(&request.command))
                .and_then(|()| self.check_size_change(&request.command))
                .and_then(|()| self.check_service(&request.command))
                .and_then(|()| self.chats.check(&request.command))
            {
                Ok(()) => self.ask_person(request, foreign, asks_only_for_foreign),
                Err(error) => self.finish(request, Err(error)),
            },
            Verdict::Deny(reason) => self.finish(request, Err(OsError::Denied(reason))),
        }
    }

    /// Whether the person wanted this talk with the agents of others, see [`crate::people`].
    fn is_expected(&self, request: &Request) -> bool {
        match &request.command {
            Command::AskPeople { people, .. } => self.is_named_by_person(request, people),
            Command::AnswerPerson { talk, text, .. } => {
                !text.is_empty() && self.answers_by_itself(talk)
            }
            _ => false,
        }
    }

    /// Whether a command certainly changes nothing but files in the folder where it runs.
    fn stays_in_folder(&self, command: &Command) -> bool {
        match command {
            Command::RunShell { network, .. } => self.confines && !network,
            _ => changes_file(command),
        }
    }

    /// Whether a file would change although no person did anything new, while they look at the
    /// past.
    fn would_end_future(&self, request: &Request) -> bool {
        // A copy has no history.
        if self.is_on_copy(request) {
            return false;
        }
        let changes_file = changes_file(&request.command);
        // An agent's command can change any file.
        let is_command = matches!(request.command, Command::RunShell { .. });
        let is_refused = self.check_moment(&request.acting_as()).is_err();
        let is_by_itself = request.step.as_ref().is_none_or(|step| step.from_timer);
        self.history.keeps_future()
            && (changes_file && is_by_itself || (changes_file || is_command) && is_refused)
    }

    /// Tells whoever wanted it why it doesn't happen now.
    pub(crate) fn refuse_in_the_past(&mut self, request: Request) {
        let reason = self.check_moment(&request.acting_as()).err().unwrap_or_else(in_the_past);
        self.finish(request, Err(reason));
    }

    /// Whether a guest wants something that would end the undone future. They could go back in the
    /// history while the person reads the question about it.
    pub(crate) fn is_guest_in_the_past(&self, request: &Request) -> bool {
        matches!(request.actor, Actor::Remote(_)) && self.would_end_future(request)
    }
}

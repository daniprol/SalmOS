//! Who may do what. [`check`] decides about every command of every app and agent, and is a pure
//! function, so the rules can be read and tested in one place.
//!
//! 1. An app can do only what its capabilities list.
//! 2. `usual` decides who has to ask. That is all there is in the mode Ask.
//! 3. Private files, hidden files and content from somebody else make more commands ask.
//! 4. What an agent does on a copy of the files asks nothing. Only the person can keep it.
//! 5. The modes Auto and YOLO let the agent do some of the rest without a question.
//!
//! The tools of outside services, the chat networks and the agents of other people have their own rules, in
//! `permissions/services.rs`, `permissions/chat.rs` and `permissions/people.rs`.
//! Who may send an `os.` message, and which of them only the person decides about, is in
//! `permissions/messages.rs`.

mod chat;
pub mod commands;
mod mail;
mod messages;
pub mod paths;
mod people;
mod services;
mod shell_line;

use os_core::{Actor, Capability, Command, MarketAction, Mode, PageAction};

use crate::harness::agent;
use crate::runtime::devices::changes_devices;
use crate::runtime::matters::decides_about_matters;
use crate::runtime::schedule::changes_schedule;
use crate::runtime::screens::moves_windows;
use crate::runtime::shortcuts::KeyChange;

use messages::{
    changes_builds, changes_desktop, changes_drawer, decides_about_copies, opens_door,
    shares_desktop, switches_tools, writes_about_person,
};
pub use messages::{changes_people, changes_servers, is_from_person, is_personal, may_send};
pub use services::Access;

/// Suggestions that a person accepted act as `agent:hint`: the person saw only the label, so
/// they get an agent's rights.
pub const HINT_NAME: &str = "hint";

/// Everything the gate needs to know about one command.
#[derive(Clone, Copy)]
pub struct Attempt<'a> {
    pub actor: &'a Actor,
    /// The window that the command comes from.
    pub window_id: &'a str,
    pub command: &'a Command,
    pub capabilities: &'a [Capability],
    /// An agent wrote some of the code that returned this command.
    pub code_was_patched: bool,
    /// The command is a `WriteFile` to a file that already exists.
    pub overwrites: bool,
    /// The mode of the agent that does this now, and Ask for everybody else.
    pub mode: Mode,
    /// The agent that wants this, or the window with its code, has got something that is not from
    /// the person, and they did not say that it is fine.
    pub has_foreign: bool,
    /// The person did it, or an original app goes on with what the person did.
    pub is_for_person: bool,
    pub reach: Reach,
    /// Only for a command of an app.
    pub limits: Limits,
    /// The agent works on a copy, and this certainly changes nothing else. The person decides later what
    /// they keep of it.
    pub stays_on_copy: bool,
    /// Only for the agents of other people: the person named whom to ask, or lets the agent answer this
    /// contact by itself.
    pub is_expected: bool,
    /// Only for a tool of an outside service.
    pub access: Access,
}

/// What is known about the files that a command is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reach {
    /// A file that probably has keys or passwords, see [`paths::is_private`].
    pub is_private: bool,
    /// A file that is hidden, see [`paths::is_hidden`].
    pub is_hidden: bool,
    /// A shell command that does nothing but read ordinary files of the workspace, see
    /// [`commands::only_reads`].
    pub only_reads: bool,
    /// A folder, for a copy. There can be anything in it, also something private.
    pub is_folder: bool,
}

/// What an app said that it keeps to, see `App::folders` and `App::sites`, and what this command has to do
/// with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    /// Whether the command is only about files in the folders of the app. `None` when it has no such limit.
    pub in_folder: Option<bool>,
    /// It gets data from a website of the app.
    pub from_site: bool,
    /// It gets data from a website that the person can add to the app, and has not added yet.
    pub from_new_site: bool,
    /// The person saw the limits and kept the app, and nobody has changed it since.
    pub is_agreed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Allow,
    /// A person has to agree first.
    Ask,
    Deny(String),
}

/// A person's click only counts as consent when the code behind the button is the original:
/// an agent could have patched `Save` to delete files. Everybody else, including the OS when
/// it delivers a result, has to ask before anything destructive.
pub fn check(attempt: &Attempt) -> Verdict {
    if let Command::UseService { tool, .. } = attempt.command {
        return services::check(attempt, tool);
    }
    if let Command::Chat { action } = attempt.command {
        return chat::check(attempt, action);
    }
    if let Command::AskPeople { .. } | Command::AnswerPerson { .. } = attempt.command {
        return people::check(attempt);
    }
    let usual = usual(attempt);
    match usual {
        Verdict::Deny(_) => usual,
        _ if attempt.is_for_person => usual,
        _ if was_agreed(attempt) => Verdict::Allow,
        _ if attempt.stays_on_copy && !attempt.reach.is_private => Verdict::Allow,
        _ if must_ask(attempt) => Verdict::Ask,
        Verdict::Ask if mode_allows(attempt) => Verdict::Allow,
        _ => usual,
    }
}

/// The person kept an app that says which folders and websites it uses. So it does what it is for without a
/// question each time, also with content from somebody else. When the agent uses the app, its own rules count.
fn was_agreed(attempt: &Attempt) -> bool {
    let Attempt { reach, limits, .. } = *attempt;
    limits.is_agreed
        && *attempt.actor != agent()
        && match attempt.command {
            Command::Fetch { .. } => limits.from_site,
            Command::WriteFile { .. }
            | Command::EditDocument { .. }
            | Command::MakeFolder { .. }
            | Command::RenamePath { .. } => {
                limits.in_folder == Some(true) && !reach.is_private && !reach.is_hidden
            }
            _ => false,
        }
}

/// What asks in every mode.
fn must_ask(attempt: &Attempt) -> bool {
    let Attempt { reach, has_foreign, mode, .. } = *attempt;
    let changes_file = changes_file(attempt.command);
    let does_more = match attempt.command {
        Command::RunShell { .. } | Command::LetProgram { .. } => !reach.only_reads,
        Command::Browse { action, .. } => !action.only_looks(),
        // An address can carry something away.
        Command::ReadPackage { .. } | Command::Fetch { .. } | Command::Market { .. } => true,
        _ => changes_file,
    };
    reach.is_private
        // Whoever wrote that content may have given the agent this idea.
        || has_foreign && does_more
        // Settings of other programs, which can make them run something.
        || reach.is_hidden && changes_file && mode != Mode::Yolo
}

/// Whether it changes files, one by one. A shell command can change any file.
pub fn changes_file(command: &Command) -> bool {
    matches!(
        command,
        Command::WriteFile { .. }
            | Command::EditDocument { .. }
            | Command::InsertPicture { .. }
            | Command::DeletePath { .. }
            | Command::RenamePath { .. }
            | Command::MakeFolder { .. }
            | Command::CopyPath { .. }
            | Command::ExportDocument { .. }
            | Command::RestorePath { .. }
            | Command::EmptyBin { .. }
    )
}

/// What the agent may do in its mode although it would usually ask. Only the agent itself has a
/// mode: code that it wrote stays when its work is done.
///
/// Auto has a list of what is safe: Undo brings a file back, and a command that only reads changes
/// nothing. No language model has a say in it.
fn mode_allows(attempt: &Attempt) -> bool {
    if *attempt.actor != agent() || attempt.code_was_patched {
        return false;
    }
    match (attempt.mode, attempt.command) {
        (Mode::Ask, _) => false,
        (
            Mode::Auto | Mode::Yolo,
            Command::WriteFile { .. } | Command::EditDocument { .. } | Command::RenamePath { .. },
        ) => true,
        (Mode::Auto, Command::RunShell { .. } | Command::LetProgram { .. }) => {
            attempt.reach.only_reads
        }
        (Mode::Yolo, Command::RunShell { .. } | Command::LetProgram { .. }) => true,
        (Mode::Yolo, Command::DeletePath { .. } | Command::Browse { .. }) => true,
        // Only the person adds a website to an app.
        (Mode::Yolo, Command::Fetch { .. }) => !attempt.limits.from_new_site,
        // Such as scheduled tasks, settings and the app drawer, which last longer than the mode.
        _ => false,
    }
}

/// The rules of the mode Ask.
fn usual(attempt: &Attempt) -> Verdict {
    let Attempt { actor, window_id, code_was_patched, .. } = *attempt;
    if let Some(needed) = needed_capability(attempt)
        && !attempt.capabilities.contains(&needed)
    {
        return Verdict::Deny(format!(
            "`{window_id}` needs the `{}` capability for this",
            needed.name()
        ));
    }
    if attempt.limits.in_folder == Some(false) {
        return Verdict::Deny(format!(
            "`{window_id}` may only use the files in its own folders, see `folders` in its `app` table"
        ));
    }
    let trusted = actor.is_owner() && !code_was_patched;
    match attempt.command {
        // The address alone can carry something away, so nothing is sent before the answer.
        Command::Fetch { .. } if attempt.limits.from_new_site => Verdict::Ask,
        Command::Fetch { .. } if !attempt.limits.from_site => Verdict::Deny(format!(
            "`{window_id}` may get data only over https from the websites in `sites` in its `app` table"
        )),
        Command::Fetch { .. } if !trusted => Verdict::Ask,
        Command::Send { msg_type, .. } | Command::Schedule { msg_type, .. }
            if is_personal(msg_type) =>
        {
            Verdict::Deny(format!("only a person can send `{msg_type}`"))
        }
        Command::Browse { action: PageAction::Touch { .. }, .. } => {
            Verdict::Deny("only a person can use the picture of a page".into())
        }
        Command::Browse { action: PageAction::OpenOutside, .. } if !trusted => {
            Verdict::Deny("only the person can open a page in their own browser".into())
        }
        Command::Browse { action: PageAction::CloseTab { .. }, .. } if !trusted => {
            Verdict::Deny("only the person can close a tab".into())
        }
        // An agent can't decide about its own work.
        Command::KeepBranch { .. } if !trusted => {
            Verdict::Deny("only the person can keep what is in a copy".into())
        }
        // It goes to the bin, and undo brings it back. That is enough for the person's own hands.
        Command::DeletePath { .. } if !trusted => Verdict::Ask,
        // Nothing brings it back, so nobody else can even ask.
        Command::EmptyBin { .. } if !trusted => {
            Verdict::Deny("only the person can empty the bin".into())
        }
        Command::EmptyBin { .. } => Verdict::Ask,
        Command::CopyPath { .. } if attempt.reach.is_folder && !trusted => Verdict::Ask,
        // Somebody wanted it to be gone.
        Command::RestorePath { .. } if !trusted => Verdict::Ask,
        Command::RunShell { ask_first, .. } if *ask_first || !trusted => Verdict::Ask,
        // Whoever comes in sees and uses the person's windows.
        Command::LetIn { .. } if *actor == agent() && !code_was_patched => Verdict::Ask,
        Command::LetIn { .. } => Verdict::Deny("only SalmOS itself can ask this".into()),
        // It has the network, so this can carry the files of its copy away.
        Command::LetProgram { .. } if *actor == agent() && !code_was_patched => Verdict::Ask,
        Command::LetProgram { .. } => {
            Verdict::Deny("only an agent of others can ask for a step of its own".into())
        }
        // An address or a form can carry anything out of this computer. An agent may have read the
        // wish to do so on a page, so only the person's own hands send something.
        Command::Browse { action, ask_first }
            if !action.only_looks() && (*ask_first || !trusted) =>
        {
            Verdict::Ask
        }
        Command::Mail { action } => mail::usual(attempt, action),
        Command::Copy { .. } if !attempt.is_for_person => {
            Verdict::Deny("only the person can put something on the clipboard".into())
        }
        Command::ReadPackage { .. } if !trusted => Verdict::Ask,
        // They reach folders that are not in the workspace.
        Command::ReadFolder { .. } | Command::FindSkills if !trusted => {
            Verdict::Deny("only the person can look for skills on this computer".into())
        }
        // It stays on this computer, and its licence is up to the person.
        Command::Dictionary { get: true, .. } if !trusted => Verdict::Ask,
        Command::Market { action: MarketAction::Find { .. } } if !trusted => Verdict::Ask,
        // Everybody can see it then, or it says something about the person.
        Command::Market { .. } if !trusted => {
            Verdict::Deny("only the person can publish an app".into())
        }
        // It goes only where the person got the app from.
        Command::ReadUpdate { .. } if code_was_patched => Verdict::Ask,
        Command::WriteFile { .. } if attempt.overwrites && !trusted => Verdict::Ask,
        Command::EditDocument { .. } | Command::InsertPicture { .. } if !trusted => Verdict::Ask,
        // Whoever looks for the file under its old name doesn't find it anymore.
        Command::RenamePath { .. } if !trusted => Verdict::Ask,
        // A task runs when nobody is there, so nobody but the person decides about it.
        Command::Send { msg_type, .. } if changes_schedule(msg_type) && !trusted => Verdict::Ask,
        // The same goes for work that wakes the agent. Only its tool can ask for it, and no app.
        Command::Send { msg_type, .. } if msg_type == "os.wait_for" => {
            if *actor == agent() && !code_was_patched {
                Verdict::Ask
            } else {
                Verdict::Deny("only the agent can ask to go on by itself".into())
            }
        }
        // A shortcut acts with the person's rights, and a saved request counts as their words.
        Command::Send { msg_type, payload, .. }
            if !trusted && let Some(change) = KeyChange::read(msg_type, payload) =>
        {
            if change.can_be_proposed() {
                Verdict::Ask
            } else {
                Verdict::Deny("only the person can change this shortcut".into())
            }
        }
        // In original code, `may_send` decides about whoever clicked. But here an agent wrote the
        // code, or the app does it by itself.
        Command::Send { window_id: target, msg_type, payload }
            if code_was_patched || *actor == Actor::System =>
        {
            let elsewhere = target.as_deref().is_some_and(|id| id != window_id);
            match msg_type.as_str() {
                // No code that an agent wrote may ever ask for a key.
                "os.secret" => Verdict::Deny("only an original app can ask for a key".into()),
                "os.mode" => Verdict::Deny("only the person can change a mode".into()),
                devices if changes_devices(devices) || moves_windows(devices) => {
                    Verdict::Deny("only the person decides about their devices".into())
                }
                shares if shares_desktop(shares) => {
                    Verdict::Deny("only the person can share this desktop".into())
                }
                work if decides_about_matters(work) => {
                    Verdict::Deny("only the person decides about the work of the agent".into())
                }
                "os.trust_skill" => Verdict::Deny("only the person can trust a skill".into()),
                "os.review_app" => Verdict::Deny("only the person can start a review".into()),
                "os.sign_in" => Verdict::Deny("only the person can connect a service".into()),
                servers if changes_servers(servers) => {
                    Verdict::Deny("only the person can add or remove a connection".into())
                }
                "os.setting" if switches_tools(payload) => {
                    Verdict::Deny("only the person can switch on a tool of a service".into())
                }
                "os.setting" if opens_door(payload) => {
                    Verdict::Deny("only the person can let in agents from outside".into())
                }
                "os.setting" if writes_about_person(payload) => {
                    Verdict::Deny("only the person writes the page about them".into())
                }
                "os.undo" | "os.undo_run" | "os.redo" | "os.travel" | "os.stop" | "os.setting"
                | "os.scale" | "os.pause_agent" | "os.resume_agent" => Verdict::Ask,
                changes if changes_drawer(changes) || changes_desktop(changes) => Verdict::Ask,
                // Only the person's own click in the original app decides about a build.
                changes if changes_builds(changes) => Verdict::Deny(
                    "only the person decides about an app that is not installed".into(),
                ),
                people if changes_people(people) => {
                    Verdict::Deny("only the person decides about the people they know".into())
                }
                copies if decides_about_copies(copies) => {
                    Verdict::Deny("only the person can keep what is in a copy".into())
                }
                "os.close" if elsewhere => Verdict::Ask,
                _ => Verdict::Allow,
            }
        }
        // The agent, or code that it wrote, could give the agent work for ever.
        Command::AskAgent { .. }
            if !is_from_person(actor) && (code_was_patched || *actor != Actor::System) =>
        {
            Verdict::Deny("the agent can't ask itself".into())
        }
        _ => Verdict::Allow,
    }
}

fn needed_capability(attempt: &Attempt) -> Option<Capability> {
    match attempt.command {
        Command::ListDir { .. }
        | Command::ReadFile { .. }
        | Command::OpenDocument { .. }
        | Command::CloseDocument { .. }
        | Command::OpenPath { .. }
        | Command::FindInDocument { .. }
        | Command::ReadCells { .. }
        | Command::OutlineDocument { .. }
        | Command::FindFiles { .. }
        | Command::ReadFolder { .. }
        | Command::FindSkills
        | Command::OpenPicture { .. } => Some(Capability::FsRead),
        // Without files, it only thinks.
        Command::Compute { files, .. } => (!files.is_empty()).then_some(Capability::FsRead),
        Command::WriteFile { .. }
        | Command::EditDocument { .. }
        | Command::RenamePath { .. }
        | Command::MakeFolder { .. }
        | Command::InsertPicture { .. }
        | Command::CopyPath { .. }
        | Command::ExportDocument { .. } => Some(Capability::FsWrite),
        Command::DeletePath { .. }
        | Command::ListBin
        | Command::RestorePath { .. }
        | Command::EmptyBin { .. } => Some(Capability::FsDelete),
        Command::RunShell { .. } | Command::LetProgram { .. } => Some(Capability::Shell),
        Command::AskAgent { .. } => Some(Capability::AskAgent),
        Command::Browse { .. }
        | Command::ReadPackage { .. }
        | Command::ReadUpdate { .. }
        | Command::Market { .. } => Some(Capability::Web),
        Command::Chat { .. } => Some(Capability::Chat),
        Command::Send { window_id, msg_type, .. } => {
            let elsewhere = window_id.as_deref().is_some_and(|id| id != attempt.window_id);
            (elsewhere || msg_type.starts_with("os.")).then_some(Capability::Desktop)
        }
        Command::Schedule { msg_type, .. } => {
            msg_type.starts_with("os.").then_some(Capability::Desktop)
        }
        // Only the Mail app puts text on the clipboard, such as a code in a letter, so the one
        // capability that it has anyway covers it. Lua has no word for `Copy`.
        Command::Mail { .. } | Command::Copy { .. } => Some(Capability::Mail),
        // It has the data of all windows.
        Command::ReadChanges { .. }
        | Command::ReadBuild { .. }
        | Command::ReadBranch { .. }
        | Command::KeepBranch { .. }
        | Command::ReadSkill { .. }
        | Command::ReadTheme { .. } => Some(Capability::Desktop),
        // `app.services` lists each tool by its name.
        Command::UseService { .. }
        // It only talks to the person, and the OS says which app it is.
        | Command::Notify { .. }
        | Command::Tell { .. }
        // The same file for everybody, and it goes nowhere but to the OS.
        | Command::Dictionary { .. }
        | Command::ReportError { .. }
        | Command::AskPeople { .. }
        | Command::AnswerPerson { .. }
        | Command::LetIn { .. } => None,
        // And `app.sites` each website.
        Command::Fetch { .. } => None,
    }
}

#[cfg(test)]
mod tests;

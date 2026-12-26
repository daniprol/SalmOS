//! The rules for the tools of outside services, such as GitHub. They are the same in every mode.
//!
//! - A tool works only when the person switched it on, and an app only gets the tools that it lists.
//! - What changes something there always asks, whoever wants it, because Undo can't take it back. Also
//!   after the person's own click: an agent or a guest can have written what is in the window.
//! - What only reads is free for the person in original apps, and for the agent until it has something
//!   that is not from the person: what is asked for can carry it to somebody else. All others ask.

use super::{Attempt, Verdict};
use crate::harness::agent;

/// What is known about the tool that a `UseService` is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Access {
    /// SalmOS has no such tool.
    #[default]
    Unknown,
    /// The person didn't switch it on.
    Off,
    /// The app doesn't say that it needs it.
    NotListed,
    Reads,
    Changes,
}

pub(super) fn check(attempt: &Attempt, tool: &str) -> Verdict {
    let Attempt { window_id, .. } = attempt;
    let is_free = attempt.is_for_person || *attempt.actor == agent() && !attempt.code_was_patched;
    match attempt.access {
        Access::Unknown => Verdict::Deny(format!("there is no tool `{tool}`")),
        Access::Off => Verdict::Deny(format!(
            "`{tool}` is switched off. Only the person can switch it on, in Settings, on the page \
             Connections"
        )),
        Access::NotListed => {
            Verdict::Deny(format!("`{window_id}` needs `{tool}` in `app.services` for this"))
        }
        Access::Reads if is_free && !attempt.has_foreign => Verdict::Allow,
        Access::Reads | Access::Changes => Verdict::Ask,
    }
}

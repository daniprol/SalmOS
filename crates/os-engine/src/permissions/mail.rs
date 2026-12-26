//! The rules for the person's mail. They are the same in every mode.
//!
//! - Nobody but the person sends anything: a letter, an answer to an invitation, a sign that they read
//!   something. An agent makes a draft, and the person reads and sends it.
//! - What changes something in the mailbox asks, unless the person did it in the original app. So does a
//!   file on its way in or out.
//! - Reading and searching are free. What an agent reads goes to the company of its model, as with every
//!   window: it reads mail because the person asked it to. But whoever has read mail has read something
//!   that is not from the person, see [`crate::origin`].

use os_core::{Actor, MailAction};

use super::{Attempt, Verdict};

pub(super) fn usual(attempt: &Attempt, action: &MailAction) -> Verdict {
    let is_human = *attempt.actor == Actor::Human;
    if is_human && !attempt.code_was_patched || action.only_reads() || action.only_drafts() {
        return Verdict::Allow;
    }
    // The original app goes on with what the person did, such as marking a letter as read that they
    // opened. Nothing leaves this way.
    if attempt.is_for_person && !leaves(action) {
        return Verdict::Allow;
    }
    match action {
        // The person clicked in an app that an agent changed, so the question shows what would leave.
        MailAction::Send { .. } | MailAction::AnswerInvite { .. } if is_human => Verdict::Ask,
        MailAction::Send { .. } => Verdict::Deny(
            "only the person can send a letter. Keep it as a draft, and say that it is ready"
                .into(),
        ),
        MailAction::AnswerInvite { .. }
        | MailAction::Unsubscribe { .. }
        | MailAction::Original { .. }
        | MailAction::AddAccount { .. }
        | MailAction::ChangeAccount { .. }
        | MailAction::RemoveAccount { .. }
        | MailAction::SignIn { .. } => {
            Verdict::Deny("only the person can do this, in the app Mail".into())
        }
        _ => Verdict::Ask,
    }
}

/// Whether somebody else gets something of it.
fn leaves(action: &MailAction) -> bool {
    matches!(
        action,
        MailAction::Send { .. }
            | MailAction::AnswerInvite { .. }
            | MailAction::Unsubscribe { .. }
            | MailAction::Original { .. }
    )
}

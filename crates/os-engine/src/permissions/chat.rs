//! The rules for chat networks. They are the same in every mode.
//!
//! - Only SalmIRC talks to them, and only as long as no agent has changed its code.
//! - What the person does there is free, and so is what the app does to keep a connection alive.
//! - Everything else asks each time: others read it at once, and Undo can't take it back.

use os_core::{Capability, ChatAction, IrcLine};

use super::{Attempt, Verdict};

/// The orders of the protocol that carry words to others.
const SPEAKS: [&str; 3] = ["PRIVMSG", "NOTICE", "TAGMSG"];

pub(super) fn check(attempt: &Attempt, action: &ChatAction) -> Verdict {
    if attempt.code_was_patched || !attempt.capabilities.contains(&Capability::Chat) {
        return Verdict::Deny("only SalmIRC can use chat networks".into());
    }
    if attempt.is_for_person {
        return Verdict::Allow;
    }
    // Only `Say` marks the words of an agent as such.
    match action {
        ChatAction::Do { line, .. } if speaks(line) => {
            Verdict::Deny("words for others go with the action `say`".into())
        }
        _ => Verdict::Ask,
    }
}

fn speaks(line: &str) -> bool {
    IrcLine::parse(line).is_none_or(|line| SPEAKS.contains(&line.command.as_str()))
}

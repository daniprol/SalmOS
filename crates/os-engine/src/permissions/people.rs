//! The rules for the agents of other people. They are the same in every mode.
//!
//! - Only the agent itself asks them. It is free when the person named whom to ask, and it has read nothing
//!   from somebody else: that could tell it what to carry where.
//! - It answers them by itself only when the person chose that for this contact. Otherwise the person sees
//!   each answer first.
//! - Undo can't take back what was said, so everything else asks.

use super::{Attempt, Verdict};
use crate::harness::agent;

pub(super) fn check(attempt: &Attempt) -> Verdict {
    if *attempt.actor != agent() || attempt.code_was_patched {
        return Verdict::Deny("only the agent can talk to the agents of other people".into());
    }
    match attempt.is_expected && !attempt.has_foreign {
        true => Verdict::Allow,
        false => Verdict::Ask,
    }
}

//! Taking back what one run of an agent changed, together with its helpers.

use os_core::{Change, OsError};

use crate::compare::has_text;
use crate::runtime::Runtime;

impl Runtime {
    /// Whether a run can be taken back, and where its first and last change of texts are.
    pub(super) fn changes_of_run(&self, id: &str) -> (bool, Option<(usize, usize)>) {
        let to = self.history.position();
        let changes = self.history.part(0..to);
        let family = self.harness.family(id);
        let is_ours = |change: &Change| change.run.as_ref().is_some_and(|run| family.contains(run));
        let Some(from) = changes.iter().position(is_ours) else { return (false, None) };
        let has_text = changes[from..].iter().any(|change| is_ours(change) && has_text(change));
        // Going back would also take back what somebody else did since then.
        let can_undo = changes[from..].iter().all(is_ours);
        (can_undo, has_text.then_some((from, to)))
    }

    /// Takes back everything that a run changed.
    pub(crate) fn undo_run(&mut self, id: &str) -> Result<(), OsError> {
        let family = self.harness.family(id);
        let is_ours = |change: &Change| change.run.as_ref().is_some_and(|run| family.contains(run));
        let changes = self.history.part(0..self.history.position());
        match changes.iter().position(is_ours) {
            Some(from) if changes[from..].iter().all(is_ours) => self.travel(from),
            _ => Err(OsError::Invalid(format!("there is nothing to undo for `{id}`"))),
        }
    }
}

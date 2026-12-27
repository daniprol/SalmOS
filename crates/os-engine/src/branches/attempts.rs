//! Several attempts at the same request, each by an agent of its own on a copy of its own. The run of the
//! request waits for them like for helpers, and then compares them for the person.

use os_core::{Attempt, BranchState, Run, tr_with};

use crate::harness::AgentPrompt;
use crate::runtime::Runtime;

/// The most that the person can ask for. Each costs as much as the request itself.
pub(crate) const MAX_ATTEMPTS: usize = 3;

impl Runtime {
    /// Starts the attempts of the run `id`, and returns their ids.
    pub(super) fn start_attempts(
        &mut self,
        id: &str,
        attempts: usize,
    ) -> Result<Vec<String>, String> {
        let task = self.harness.task(id).ok_or("the run is over")?;
        let prompt = task.prompt.clone();
        let conversation = self.harness.run(id).ok_or("the run is over")?.conversation.clone();
        let mut ids = Vec::new();
        for number in 1..=attempts.min(MAX_ATTEMPTS) {
            let prompt = AgentPrompt {
                conversation: Some(conversation.clone()),
                copies: Some(1),
                attempt: Some(Attempt { of: id.into(), number }),
                ..prompt.clone()
            };
            let run = self.new_run(&prompt, false);
            ids.push(run.id.clone());
            let name = tr_with("Attempt {number}", &[("number", &number)]);
            let attempt = run.id.clone();
            // Without a mode of its own, it has the one of its parent.
            self.add_run(Run { parent: Some(id.into()), name, mode: None, ..run });
            self.add_task(&attempt, prompt);
        }
        Ok(ids)
    }

    /// Whether a run has started attempts, so that all it can do is to compare them.
    pub(super) fn has_attempts(&self, id: &str) -> bool {
        self.branches.iter().any(|it| it.branch.attempt.as_ref().is_some_and(|it| it.of == id))
    }

    /// Whether the copy of a run is still being compared.
    pub(crate) fn is_being_compared(&self, run: &Run) -> bool {
        let branch = run.branch.as_ref().and_then(|id| self.branches.get(id));
        branch.is_some_and(|it| it.branch.state == BranchState::Working)
    }

    /// What an attempt changed, for the agent that compares them.
    pub(crate) fn brief_of(&self, run: &Run) -> Option<&str> {
        let branch = self.branches.get(run.branch.as_ref()?)?;
        branch.branch.attempt.is_some().then_some(&*branch.brief)
    }
}

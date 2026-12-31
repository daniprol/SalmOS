//! The runs of a caller. Nobody tells SalmOS when a request begins and ends in the other program. So a run begins with a
//! call, and ends when the caller says what it did or has been quiet for a while. Then the person sees its marks and can undo all of it.

use os_core::{Mode, Outcome, Run, Scope, Source, ToolCall, ToolResult};

use super::{Access, CALLER, caller_of, request_of};
use crate::desktop::DESKTOP_ID;
use crate::harness::AgentPrompt;
use crate::runtime::Runtime;

/// After this time without a call, a run is over.
pub(super) const QUIET_MS: u64 = 120_000;
/// Then the next one begins, so that no run grows for ever.
const MAX_CALLS: usize = 400;

impl Runtime {
    /// Gives the next call of a caller to its run, and begins one when there is none.
    pub(super) fn go_on_for_caller(&mut self, id: &str) {
        if self.harness.goes_on_for_caller(id) {
            return;
        }
        let Some(caller) = self.callers.with_id(id) else { return };
        let (name, access) = (caller.name.clone(), caller.access.clone());
        let window_id = match &access {
            Access::Has(Scope::Window { id }) => id.clone(),
            _ => DESKTOP_ID.into(),
        };
        let prompt = AgentPrompt {
            window_id,
            conversation: Some(format!("{CALLER}{id}")),
            prompt: request_of(&name),
            foreign: vec![Source::Program { name: name.clone() }],
            ..AgentPrompt::default()
        };
        let started_ms = Some((self.clock)());
        let run = Run {
            program: name.clone(),
            outcome: Outcome::Working,
            started_ms,
            mode: Some(Mode::Ask),
            ..self.new_run(&prompt, false)
        };
        let run_id = run.id.clone();
        self.add_run(run);
        let first = (access == Access::Asked).then_some(ToolCall::LetIn { name });
        self.add_task_of_caller(&run_id, prompt, id, first);
    }

    /// The next call for a run that has nothing to do. `None` when the caller has not called.
    pub(crate) fn next_of_caller(&mut self, id: &str) -> Option<ToolCall> {
        let caller = self.callers.with_id(id)?;
        let (call, answer) = caller.calls.pop_front()?;
        caller.answer = Some(answer);
        Some(call)
    }

    /// Whether a run has done so much that the next call begins a new one.
    pub(crate) fn is_long_visit(calls: usize) -> bool {
        calls >= MAX_CALLS
    }

    /// A call of a run is done.
    pub(crate) fn answer_caller(&mut self, id: &str, call: &ToolCall, result: &ToolResult) {
        let now = (self.clock)();
        let Some(caller) = self.callers.with_id(id) else { return };
        caller.called_ms = now;
        // SalmOS itself made this one.
        if matches!(call, ToolCall::LetIn { .. }) {
            if !result.ok {
                caller.end();
            }
            return;
        }
        if let Some(answer) = caller.answer.take() {
            answer(result.clone());
        }
    }

    /// A run is over. When the person stopped it, the caller must not simply go on with the next one.
    pub(crate) fn visit_ended(&mut self, conversation: &str, outcome: &Outcome) {
        let Some(id) = caller_of(conversation) else { return };
        let Some(caller) = self.callers.with_id(id) else { return };
        if *outcome == Outcome::Stopped {
            caller.end();
            self.version += 1;
        } else if !caller.calls.is_empty() {
            let id = id.to_string();
            self.go_on_for_caller(&id);
        }
    }

    /// Ends the runs of callers that have been quiet.
    pub(crate) fn end_quiet_visits(&mut self) {
        let now = (self.clock)();
        let is_quiet = |caller: &&super::Calling| caller.called_ms.saturating_add(QUIET_MS) <= now;
        let quiet = self.callers.all.iter().filter(is_quiet);
        let quiet: Vec<String> = quiet.map(|caller| caller.id.clone()).collect();
        for id in quiet {
            if let Some(run) = self.harness.resting_run_of(&id) {
                self.end_task(&run, None);
            }
        }
    }

    /// The caller is gone. What it did is over, and what it waits for is nobody's any more.
    pub(super) fn finish_visit(&mut self, id: &str) {
        match self.harness.resting_run_of(id) {
            Some(run) => self.end_task(&run, None),
            None => self.stop_caller(id),
        }
    }

    pub(super) fn stop_caller(&mut self, id: &str) {
        let conversation = format!("{CALLER}{id}");
        self.stop_runs(|run| run.conversation == conversation);
    }
}

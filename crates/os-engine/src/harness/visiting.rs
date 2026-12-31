//! The tasks of agents outside of SalmOS, see [`crate::callers`]. They have no brain here: a task gets one call after
//! the other, and rests in between.

use os_core::ToolCall;

use super::task::Wait;
use super::{AgentPrompt, Harness};
use crate::runtime::Runtime;

impl Harness {
    /// Wakes the task of a caller for its next call. Returns false when there is no task.
    pub(crate) fn goes_on_for_caller(&mut self, caller: &str) -> bool {
        let task = self.tasks.iter_mut().find(|task| task.caller.as_deref() == Some(caller));
        let Some(task) = task else { return false };
        if matches!(task.waiting_for, Wait::Caller) {
            task.waiting_for = Wait::Nothing;
        }
        true
    }

    /// Whether a run waits for the next call of its caller.
    pub(super) fn rests(&self, run: &str) -> bool {
        let mut tasks = self.tasks.iter();
        tasks.any(|task| task.id == run && matches!(task.waiting_for, Wait::Caller))
    }

    /// The run of a caller that has nothing to do until the next call.
    pub(crate) fn resting_run_of(&self, caller: &str) -> Option<String> {
        let mut tasks = self.tasks.iter();
        let task = tasks.find(|task| task.caller.as_deref() == Some(caller))?;
        matches!(task.waiting_for, Wait::Caller).then(|| task.id.clone())
    }
}

impl Runtime {
    /// `first` comes before all calls of the caller.
    pub(crate) fn add_task_of_caller(
        &mut self,
        id: &str,
        prompt: AgentPrompt,
        caller: &str,
        first: Option<ToolCall>,
    ) {
        self.add_task(id, prompt);
        if let Some(task) = self.harness.task(id) {
            task.caller = Some(caller.into());
            task.is_prepared = true;
            task.calls = first.into_iter().collect();
        }
        self.note_windows(id);
    }

    /// Gives a task its next call, or lets it rest.
    pub(super) fn take_next_of_caller(&mut self, id: &str, caller: &str) {
        let Some(task) = self.harness.task(id) else { return };
        if Runtime::is_long_visit(task.history.len()) {
            return self.end_task(id, None);
        }
        let next = self.next_of_caller(caller);
        let Some(task) = self.harness.task(id) else { return };
        match next {
            Some(call) => task.calls.push_back(call),
            None => task.waiting_for = Wait::Caller,
        }
    }

    /// The person gave a window to a caller, so its first run is about that one.
    pub(crate) fn move_visit(&mut self, caller: &str, window_id: &str) {
        let mut tasks = self.harness.tasks.iter_mut();
        let Some(task) = tasks.find(|task| task.caller.as_deref() == Some(caller)) else { return };
        task.prompt.window_id = window_id.into();
        let (id, title) = (task.id.clone(), self.title_of(window_id));
        self.change_run(&id, |run| {
            (run.window_id, run.window_title) = (window_id.into(), title);
        });
        self.store_run(&id);
    }
}

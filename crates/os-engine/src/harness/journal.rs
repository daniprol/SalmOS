//! What survives a crash in the middle of the agent's work.
//!
//! Every tool call is stored before it runs and again with its result. The open requests are
//! stored as well. After a restart nothing runs again by itself, because nobody knows how far
//! the last call got: the steps are closed and the person is told.

use os_core::ui::Outcome;
use os_core::{JournalStep, OsError, ToolResult};
use serde_json::json;

use super::AgentPrompt;
use crate::runtime::Runtime;

/// The name of the open requests among the store's values.
const OPEN_REQUESTS: &str = "agent_requests";
const INTERRUPTED: &str = "interrupted by a restart, so it may or may not have happened";

impl Runtime {
    /// Stores the requests that the agent has not finished.
    pub(super) fn save_tasks(&mut self) -> Result<(), OsError> {
        let open: Vec<&AgentPrompt> = self.harness.tasks.iter().map(|task| &task.prompt).collect();
        self.store.set_value(OPEN_REQUESTS, &json!(open))
    }

    /// Closes what the last session left open, once, and says so in the agent box.
    pub(crate) fn close_interrupted_tasks(&mut self) -> Result<(), OsError> {
        for step in self.store.unfinished_steps()? {
            let result = Some(ToolResult::error(INTERRUPTED));
            self.store.put_step(&JournalStep { result, ..step })?;
        }
        let saved = self.store.value(OPEN_REQUESTS)?.unwrap_or_default();
        let open: Vec<AgentPrompt> = serde_json::from_value(saved).unwrap_or_default();
        if open.is_empty() {
            return Ok(());
        }
        for prompt in open {
            let id = format!("task-{}", self.next_id());
            let outcome = Outcome::Failed("a restart interrupted this".into());
            self.add_exchange(&id, &prompt, outcome.clone());
            self.scheduled_task_ended(prompt.scheduled, outcome, String::new());
        }
        self.save_tasks()
    }
}

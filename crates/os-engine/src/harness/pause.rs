//! Pausing all agents or one of them. They keep their requests, but start nothing: no model call and no tool. What
//! runs already comes to its end, and its result waits.

use os_core::{OsError, to_translate};
use serde_json::json;

use crate::runtime::Runtime;

/// The name of the reason among the store's values. A restart must not wake an agent that somebody
/// paused, because its scheduled tasks would go on.
const PAUSED: &str = "agent_paused";
pub(crate) const BY_PERSON: &str = to_translate("The agent is paused");

impl Runtime {
    /// Pauses all agents for a reason that the person can read, or lets them go on.
    pub(crate) fn pause_agent(&mut self, reason: Option<&str>) -> Result<(), OsError> {
        self.harness.paused = reason.map(String::from);
        self.version += 1;
        self.store.set_value(PAUSED, &json!(reason))
    }

    /// The same for one run and those that help it.
    pub(crate) fn pause_run(&mut self, id: &str, pause: bool) -> Result<(), OsError> {
        if !self.harness.run(id).is_some_and(|run| run.outcome.is_open()) {
            return Err(OsError::Invalid(format!("the agent `{id}` does not work any more")));
        }
        self.change_run(id, |run| run.paused = pause);
        Ok(())
    }

    pub(crate) fn load_pause(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(PAUSED)?;
        self.harness.paused = saved.and_then(|reason| reason.as_str().map(String::from));
        Ok(())
    }
}

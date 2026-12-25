//! Pausing the agent. It keeps its requests, but starts nothing: no model call and no tool. What
//! runs already comes to its end, and its result waits.

use os_core::OsError;
use serde_json::json;

use crate::runtime::Runtime;

/// The name of the reason among the store's values. A restart must not wake an agent that somebody
/// paused, because its scheduled tasks would go on.
const PAUSED: &str = "agent_paused";
pub(crate) const BY_PERSON: &str = "The agent is paused";

impl Runtime {
    /// Pauses the agent for a reason that the person can read, or lets it go on.
    pub(crate) fn pause_agent(&mut self, reason: Option<&str>) -> Result<(), OsError> {
        self.harness.paused = reason.map(String::from);
        self.version += 1;
        self.store.set_value(PAUSED, &json!(reason))
    }

    pub(crate) fn load_pause(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(PAUSED)?;
        self.harness.paused = saved.and_then(|reason| reason.as_str().map(String::from));
        Ok(())
    }
}

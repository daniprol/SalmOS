//! Remembers what the calls to language models cost.

use os_core::{LlmCall, Usage};

use crate::runtime::Runtime;

impl Runtime {
    /// Stores the calls that a job made, also when nobody waits for its answer anymore.
    /// `task_id` is `None` for a suggestion.
    pub(crate) fn note_costs(&mut self, window_id: &str, task_id: Option<&str>, usage: Vec<Usage>) {
        let at_ms = (self.clock)();
        for usage in usage {
            let (window_id, task_id) = (window_id.into(), task_id.map(String::from));
            let call = LlmCall { at_ms, window_id, task_id, usage };
            if let Err(error) = self.store.add_llm_call(&call) {
                self.show_error("", error.to_string());
            }
            self.version += 1;
        }
    }
}

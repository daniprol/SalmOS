//! The agents that an agent starts for parts of a long job. Each is a run of its own with its own
//! window, steps and costs, and all of them work at the same time. The agent that started them waits,
//! and then gets what each of them said.
//!
//! There are limits, so that a model can't start agents without end: helpers have no helpers, and
//! their number is limited. What they cost counts for the request that they are for.

use os_core::agent::Helper;
use os_core::{Outcome, Run, ToolResult};
use serde_json::{Value, json};

use super::AgentPrompt;
use super::memory::add_new;
use crate::desktop::DESKTOP_ID;
use crate::runtime::Runtime;

/// How many helpers one call can start, and how many one request.
const MAX_AT_ONCE: usize = 6;
const MAX_FOR_REQUEST: usize = 12;

impl Runtime {
    /// Starts the helpers of the run `id`. Returns their ids. All of them start, or none.
    pub(super) fn start_helpers(
        &mut self,
        id: &str,
        helpers: Vec<Helper>,
    ) -> Result<Vec<String>, String> {
        let Some(task) = self.harness.task(id) else { return Err("the run is over".into()) };
        let prompt = task.prompt.clone();
        let Some(parent) = self.harness.run(id).cloned() else {
            return Err("the run is over".into());
        };
        self.check_helpers(&parent, &helpers)?;
        let mut ids = Vec::new();
        for Helper { name, goal, window_id } in helpers {
            let prompt = AgentPrompt {
                window_id: window_id.unwrap_or_else(|| parent.window_id.clone()),
                conversation: Some(parent.conversation.clone()),
                prompt: goal,
                background: prompt.background,
                ..AgentPrompt::default()
            };
            let run = self.new_run(&prompt, false);
            ids.push(run.id.clone());
            // Its goal can have words that the other agent has read somewhere.
            let mut foreign = run.foreign.clone();
            add_new(&mut foreign, &parent.foreign);
            let (parent, name) = (Some(parent.id.clone()), name.trim().into());
            let id = run.id.clone();
            self.add_run(Run { parent, name, foreign, mode: None, ..run });
            self.add_task(&id, prompt);
        }
        Ok(ids)
    }

    fn check_helpers(&self, parent: &Run, helpers: &[Helper]) -> Result<(), String> {
        if parent.parent.is_some() {
            return Err("a helper can't start other agents, so do it yourself".into());
        }
        if helpers.is_empty() || helpers.len() > MAX_AT_ONCE {
            return Err(format!("`agents` must have 1 to {MAX_AT_ONCE} entries"));
        }
        let before = self.harness.family(&parent.id).len() - 1;
        if before + helpers.len() > MAX_FOR_REQUEST {
            return Err(format!(
                "one request can start {MAX_FOR_REQUEST} agents, and this one had {before} already. \
                 Do the rest yourself"
            ));
        }
        for Helper { name, goal, window_id } in helpers {
            if name.trim().is_empty() || goal.trim().is_empty() {
                return Err("every agent needs a `name` and a `goal`".into());
            }
            let window_id = window_id.as_deref().unwrap_or(&parent.window_id);
            if window_id != DESKTOP_ID && self.windows.get(window_id).is_none() {
                let error = os_core::OsError::UnknownWindow(window_id.into());
                return Err(self.explain(error));
            }
        }
        Ok(())
    }

    /// What the helpers said. `None` while one of them still works.
    pub(super) fn result_of_helpers(&mut self, ids: &[String]) -> Option<ToolResult> {
        let runs: Vec<Run> = ids.iter().filter_map(|id| self.harness.run(id)).cloned().collect();
        if runs.iter().any(|run| run.outcome.is_open()) {
            return None;
        }
        // Whoever reads their words has read what they read.
        let parent = runs.first().and_then(|run| run.parent.clone()).unwrap_or_default();
        self.change_run(&parent, |parent| {
            runs.iter().for_each(|run| add_new(&mut parent.foreign, &run.foreign));
        });
        Some(ToolResult::ok(runs.iter().map(report).collect::<Vec<Value>>()))
    }
}

fn report(run: &Run) -> Value {
    let mut report = json!({ "name": run.name, "reply": run.reply, "did": run.deeds() });
    match &run.outcome {
        Outcome::Failed(problem) => report["problem"] = json!(problem),
        Outcome::Stopped => report["problem"] = json!("the person stopped this agent"),
        _ => {}
    }
    report
}

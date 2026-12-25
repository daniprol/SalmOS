//! The requests that the agent has not finished: what they are, and how to stop them.

use os_core::agent::FsOp;
use os_core::{Actor, Command, Outcome, ToolCall, ToolResult, WorkItem, WorkKind};

use super::AgentPrompt;
use super::conversation::cut_line;
use super::task::{Task, Wait};
use crate::runtime::Runtime;

/// How much of a request the history remembers.
const MAX_WHY: usize = 200;

impl Runtime {
    /// Stops some of the agent's work, also what is still in the queue. A shell command that is
    /// running already ends on its own, and nobody hears about it.
    pub(crate) fn cancel_tasks(&mut self, is_for_it: impl Fn(&Task) -> bool) {
        let ids = self.harness.tasks.iter().filter(|task| is_for_it(task));
        let ids: Vec<_> = ids.map(|task| (task.id.clone(), task.prompt.scheduled)).collect();
        let running = self.harness.tasks.pop_front_if(|task| is_for_it(task));
        if let Some(task) = running.as_ref().filter(|task| task.turns > 0) {
            self.harness.last_task = Some((task.id.clone(), task.from));
        }
        let stopped = match running.map(|task| task.waiting_for) {
            Some(Wait::Result { ticket, step }) => {
                self.questions.retain(|question| question.request.ticket != Some(ticket));
                Some(step)
            }
            Some(Wait::Followed(step)) => {
                if let Some(followed) = self.harness.followed.take() {
                    self.questions.retain(|it| !it.request.belongs_to(followed.seq));
                }
                Some(step)
            }
            _ => None,
        };
        if let Some(step) = stopped {
            self.finish_step(step, ToolResult::error("the person stopped the agent"));
        }
        self.harness.tasks.retain(|task| !is_for_it(task));
        for (id, scheduled) in ids {
            self.end_run(&id, scheduled, Outcome::Stopped);
        }
        self.tasks_changed();
    }

    /// A window was closed.
    pub(crate) fn forget_window(&mut self, window_id: &str) {
        self.cancel_tasks(|task| task.prompt.window_id == window_id);
        self.harness.threads.remove(window_id);
        self.harness.noticed.take_if(|(_, event)| event.message.window_id == window_id);
    }

    /// The id of the task that the agent works on.
    pub(crate) fn current_task(&self) -> Option<String> {
        self.harness.tasks.front().map(|task| task.id.clone())
    }

    /// The files that the agent writes next, before it does anything else.
    pub(crate) fn next_file_writes(&self) -> Vec<Command> {
        let mut writes = Vec::new();
        let calls = self.harness.tasks.front().map(|task| task.calls.iter());
        for call in calls.into_iter().flatten() {
            let ToolCall::FsOps { op: FsOp::Write, path, content, .. } = call else { break };
            writes.push(Command::WriteFile { path: path.clone(), content: content.clone() });
        }
        writes
    }

    /// The run that this actor works on.
    pub(crate) fn run_of(&self, actor: &Actor) -> Option<String> {
        self.current_task().filter(|_| *actor == super::agent())
    }

    /// What the agent does something for now, to go after `The agent did this`.
    pub(crate) fn why(&self, actor: &Actor) -> Option<String> {
        let task = self.harness.tasks.front().filter(|_| *actor == super::agent())?;
        let AgentPrompt { prompt, scheduled, .. } = &task.prompt;
        let what = if scheduled.is_some() { "your scheduled task" } else { "the request" };
        Some(format!("because of {what} “{}”", cut_line(prompt.trim(), MAX_WHY)))
    }

    /// Whether the agent has not finished a scheduled task yet.
    pub(crate) fn has_scheduled_task(&self, id: u64) -> bool {
        self.harness.tasks.iter().any(|task| task.prompt.scheduled == Some(id))
    }

    /// What the agent has to do, for the activity monitor.
    pub(crate) fn agent_work(&self) -> Vec<WorkItem> {
        let item = |task: &Task| {
            let is_scheduled = task.prompt.scheduled.is_some();
            let (kind, by) = match is_scheduled {
                true => (WorkKind::Scheduled, "Scheduled"),
                false => (WorkKind::Request, "You"),
            };
            WorkItem {
                kind,
                id: task.id.clone(),
                what: task.prompt.prompt.clone(),
                by: by.into(),
                since_ms: task.since_ms,
            }
        };
        self.harness.tasks.iter().map(item).collect()
    }

    /// Whether anybody answers when a person asks.
    pub(crate) fn has_agent(&self) -> bool {
        self.harness.brain.is_some()
    }

    /// Who that is, for people.
    pub(crate) fn brain_name(&self) -> Option<String> {
        self.harness.brain_name.clone()
    }
}

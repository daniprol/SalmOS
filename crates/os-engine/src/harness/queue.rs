//! The tasks that the agents have not finished: whose turn it is, what they do it for, and how to
//! stop them.

use os_core::agent::FsOp;
use os_core::{Command, Outcome, Run, ToolCall, ToolResult, WorkItem, WorkKind, tr, tr_with};

use super::conversation::cut_line;
use super::task::{Task, Wait};
use super::{Harness, agent};
use crate::history::Author;
use crate::runtime::Runtime;

/// How much of a request the history remembers.
const MAX_WHY: usize = 200;

impl Harness {
    /// A run and everything that helps it.
    pub(crate) fn family(&self, id: &str) -> Vec<String> {
        let mut family = vec![id.to_string()];
        // A helper is always younger than whoever started it.
        for run in &self.runs {
            if run.parent.as_ref().is_some_and(|parent| family.contains(parent)) {
                family.push(run.id.clone());
            }
        }
        family
    }

    /// Whether a request of this conversation is not over.
    pub(crate) fn is_at_work(&self, conversation: &str) -> bool {
        self.runs.iter().any(|run| run.conversation == conversation && run.outcome.is_open())
    }

    /// What a run did so far.
    pub(crate) fn steps_of(&self, id: &str) -> &[(ToolCall, ToolResult)] {
        self.tasks.iter().find(|task| task.id == id).map_or(&[], |task| &task.history)
    }

    /// The request that a run is for: its own, or that of the run which it helps.
    pub(crate) fn request_of(&self, id: &str) -> Option<&Run> {
        let run = self.run(id)?;
        match &run.parent {
            Some(parent) => self.request_of(parent),
            None => Some(run),
        }
    }
}

impl Runtime {
    /// Whether a task may start something new: it is not paused, and it is the first of its
    /// conversation. A helper goes on while the run that it helps may.
    pub(super) fn may_go_on(&self, id: &str) -> bool {
        let Some(run) = self.harness.run(id) else { return false };
        if self.harness.paused.is_some() || run.paused {
            return false;
        }
        if let Some(parent) = &run.parent {
            return self.may_go_on(parent);
        }
        let mut runs = self.harness.runs.iter();
        let is_open = |it: &&Run| {
            it.conversation == run.conversation && it.parent.is_none() && it.outcome.is_open()
        };
        runs.find(is_open).is_some_and(|first| first.id == id)
    }

    /// Stops some of the agents, with those that help them, and the commands that they wait for.
    pub(crate) fn stop_runs(&mut self, is_for_it: impl Fn(&Run) -> bool) {
        let is_open = |run: &&Run| run.outcome.is_open() && is_for_it(run);
        let ids: Vec<String> =
            self.harness.runs.iter().filter(is_open).map(|it| it.id.clone()).collect();
        let ids: Vec<String> = ids.iter().flat_map(|id| self.harness.family(id)).collect();
        self.questions.retain(|question| {
            let run = question.request.run();
            !run.is_some_and(|run| ids.iter().any(|id| id == run))
        });
        for id in ids {
            let Some(index) = self.harness.tasks.iter().position(|task| task.id == id) else {
                continue;
            };
            self.stop_programs_of_run(&id);
            let task = self.harness.tasks.remove(index);
            if let Wait::Result { step, .. } | Wait::Followed(step) | Wait::Helpers { step, .. } =
                task.waiting_for
            {
                self.finish_step(step, ToolResult::error("the person stopped the agent"));
            }
            self.end_run(&id, task.prompt.scheduled, Outcome::Stopped);
        }
    }

    /// A window was closed.
    pub(crate) fn forget_window(&mut self, window_id: &str) {
        self.stop_runs(|run| run.window_id == window_id);
        self.forget_choices(window_id);
        self.harness.noticed.take_if(|(_, event)| event.message.window_id == window_id);
    }

    /// The files that a run writes next, before it does anything else.
    pub(crate) fn next_file_writes(&self, run: Option<&str>) -> Vec<Command> {
        let mut writes = Vec::new();
        let task = self.harness.tasks.iter().find(|task| Some(task.id.as_str()) == run);
        for call in task.into_iter().flat_map(|task| &task.calls) {
            let ToolCall::FsOps { op: FsOp::Write, path, content, .. } = call else { break };
            writes.push(Command::WriteFile { path: path.clone(), content: content.clone() });
        }
        writes
    }

    /// What the agent does something for, to go after `The agent did this`.
    pub(crate) fn why(&self, by: &Author) -> Option<String> {
        let run = by.run.as_ref().filter(|_| by.actor == agent())?;
        let request = self.harness.request_of(run)?;
        let is_scheduled = request.scheduled().is_some();
        let what = if is_scheduled { tr("your scheduled task") } else { tr("the request") };
        Some(tr_with(
            "because of {what} “{request}”",
            &[("what", &what), ("request", &cut_line(request.request.trim(), MAX_WHY))],
        ))
    }

    /// Whether the agent has not finished a scheduled task yet.
    pub(crate) fn has_scheduled_task(&self, id: u64) -> bool {
        self.harness.tasks.iter().any(|task| task.prompt.scheduled == Some(id))
    }

    /// What the agents have to do, for the activity monitor.
    pub(crate) fn agent_work(&self) -> Vec<WorkItem> {
        let item = |task: &Task| {
            let run = self.harness.run(&task.id);
            let (kind, by) = match task.prompt.scheduled {
                Some(_) => (WorkKind::Scheduled, tr("Scheduled")),
                None if run.is_some_and(|run| run.parent.is_some()) => {
                    (WorkKind::Request, tr("Another agent"))
                }
                None => (WorkKind::Request, tr("You")),
            };
            WorkItem {
                kind,
                id: task.id.clone(),
                what: task.prompt.prompt.clone(),
                by: by.into(),
                since_ms: run.and_then(|run| run.started_ms),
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

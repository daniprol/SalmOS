//! What a conversation remembers: its runs are stored, so that a follow-up question makes sense also
//! after a restart, and the model gets the earlier ones with each new request.

use os_core::agent::Earlier;
use os_core::{
    JournalStep, Mode, OsError, Outcome, Run, RunStep, StepKind, StepState, ToolResult, tr,
};
use serde_json::json;

use super::conversation::end_open_step;
use super::cut_middle;
use crate::runtime::Runtime;

/// How many requests of one conversation are kept, and how many of all. Their helpers come on top.
const MAX_IN_CONVERSATION: usize = 12;
const MAX_REQUESTS: usize = 40;
/// How much the model gets to know about the earlier requests of its conversation, in bytes, and
/// about each step of them.
const MAX_EARLIER: usize = 12_000;
const MAX_EARLIER_STEP: usize = 600;

/// The name of the conversations among the store's values.
const CONVERSATIONS: &str = "agent_conversations";
const INTERRUPTED: &str = "interrupted by a restart, so it may or may not have happened";

impl Runtime {
    /// Brings back the runs of the last session. Nothing goes on by itself, because nobody knows how
    /// far the last tool call got. The person hears about it, and can ask the agent to go on.
    pub(crate) fn load_runs(&mut self) -> Result<(), OsError> {
        for step in self.store.unfinished_steps()? {
            let result = Some(ToolResult::error(INTERRUPTED));
            self.store.put_step(&JournalStep { result, ..step })?;
        }
        self.harness.runs = self.store.runs()?.into();
        let saved = self.store.value(CONVERSATIONS)?;
        let saved = saved.and_then(|saved| serde_json::from_value(saved).ok());
        self.harness.conversations = saved.unwrap_or_default();
        for conversation in &mut self.harness.conversations {
            // Both end with the session that the person gave them to.
            conversation.trusted.clear();
            if conversation.mode == Mode::Yolo {
                conversation.mode = Mode::Ask;
            }
        }
        let now = (self.clock)();
        let mut interrupted = Vec::new();
        for run in self.harness.runs.iter_mut().filter(|run| run.outcome.is_open()) {
            run.outcome = Outcome::Failed(tr("a restart interrupted this").into());
            run.ended_ms = Some(now);
            end_open_step(run, now);
            interrupted.push(run.clone());
        }
        for run in interrupted {
            self.store.put_run(&run)?;
            self.scheduled_task_ended(run.scheduled(), run.outcome, run.reply);
            self.round_ended(&run.id);
        }
        Ok(())
    }

    /// Remembers how far a run is.
    pub(crate) fn store_run(&mut self, id: &str) {
        let Some(run) = self.harness.runs.iter().find(|run| run.id == id) else { return };
        if let Err(error) = self.store.put_run(run) {
            self.show_error("", error.to_string());
        }
    }

    pub(super) fn store_conversations(&mut self) -> Result<(), OsError> {
        self.store.set_value(CONVERSATIONS, &json!(self.harness.conversations))
    }

    /// Forgets what the person chose for a conversation, such as its mode, and the copy that it works on.
    pub(super) fn forget_choices(&mut self, id: &str) {
        let left = self.branches.leave_conversation(id);
        self.show_problem(left);
        if self.harness.conversations.iter().any(|known| known.id == id) {
            self.harness.conversations.retain(|known| known.id != id);
            if let Err(error) = self.store_conversations() {
                self.show_error("", error.to_string());
            }
        }
    }

    /// Forgets what is over in a conversation, and what the person chose for it.
    pub(crate) fn forget_conversation(&mut self, id: &str) {
        self.forget_choices(id);
        let is_over = |run: &&Run| run.conversation == id && !run.outcome.is_open();
        let ids = self.harness.runs.iter().filter(is_over).map(|run| run.id.clone()).collect();
        self.forget_runs(ids);
    }

    /// Makes room when there are too many runs.
    pub(super) fn forget_old_runs(&mut self) {
        let requests = || self.harness.runs.iter().filter(|run| run.parent.is_none());
        let Some(latest) = self.harness.runs.back().map(|run| run.conversation.clone()) else {
            return;
        };
        let in_conversation = requests().filter(|run| run.conversation == latest).count();
        let has_too_many = |run: &&Run| {
            in_conversation > MAX_IN_CONVERSATION && run.conversation == latest
                || requests().count() > MAX_REQUESTS
        };
        let oldest = requests().filter(has_too_many).find(|run| !run.outcome.is_open());
        if let Some(oldest) = oldest {
            let (ids, conversation) =
                (self.harness.family(&oldest.id), oldest.conversation.clone());
            self.keep_for_yolo(&conversation, &ids);
            self.forget_runs(ids);
        }
    }

    fn forget_runs(&mut self, ids: Vec<String>) {
        if ids.is_empty() {
            return;
        }
        self.harness.runs.retain(|run| !ids.contains(&run.id));
        self.version += 1;
        for id in ids {
            if let Err(error) = self.store.remove_run(&id) {
                self.show_error("", error.to_string());
            }
        }
    }

    /// The requests of the same conversation before this one, oldest first. The latest come with
    /// what went in and out of their steps, as long as there is room. The agent can look up the rest.
    pub(super) fn earlier_runs(&self, id: &str) -> Vec<Earlier> {
        let Some(run) = self.harness.run(id).filter(|run| run.parent.is_none()) else {
            return Vec::new();
        };
        let is_earlier = |it: &&Run| {
            it.conversation == run.conversation && it.parent.is_none() && !it.outcome.is_open()
        };
        let mut earlier = Vec::new();
        let mut left = MAX_EARLIER;
        for run in self.harness.runs.iter().rev().filter(is_earlier) {
            let size = |it: &Earlier| json!(it).to_string().len();
            let mut remembered = remember(run, true);
            if size(&remembered) > left {
                remembered = remember(run, false);
            }
            let Some(rest) = left.checked_sub(size(&remembered)) else { break };
            left = rest;
            earlier.push(remembered);
        }
        earlier.reverse();
        earlier
    }
}

fn remember(run: &Run, with_details: bool) -> Earlier {
    let is_worth_it = |step: &&RunStep| !matches!(step.kind, StepKind::Think | StepKind::Say);
    let in_words = |step: &RunStep| {
        let mut text = step.label.clone();
        if step.state == StepState::Failed {
            text += " (failed)";
        }
        for (name, detail) in [("input", &step.input), ("output", &step.output)] {
            if with_details && !detail.is_empty() {
                text += &format!("\n{name}: {}", cut_middle(detail, MAX_EARLIER_STEP));
            }
        }
        text
    };
    Earlier {
        request: cut_middle(&run.request, MAX_EARLIER / 4),
        steps: run.steps.iter().filter(is_worth_it).map(in_words).collect(),
        reply: cut_middle(&run.reply, MAX_EARLIER / 4),
        outcome: run.outcome.clone(),
    }
}

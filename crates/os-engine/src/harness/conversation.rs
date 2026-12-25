//! What the person sees of the agent's work: every request, what was done for it, and the answer.
//! All of it is in the agent box and nowhere else, whatever window a request is about.

use os_core::{
    Actor, AgentStatus, Conversation, Message, OsError, Outcome, Run, RunStep, StepState, ToolCall,
    ToolResult,
};
use serde_json::json;

use super::AgentPrompt;
use crate::builds::build_of;
use crate::compare::has_text;
use crate::desktop::DESKTOP_ID;
use crate::permissions::is_from_person;
use crate::runtime::{Origin, Runtime};

/// How many requests the box remembers.
const MAX_RUNS: usize = 20;
/// The registry id of the app that shows the agents.
const AGENTS_ID: &str = "agents";
/// Tells an app what became of its question.
const DONE: &str = "agent_done";

impl Runtime {
    pub(crate) fn agent_status(&self) -> AgentStatus {
        let mut runs: Vec<Run> = self.harness.runs.iter().cloned().collect();
        if let Some((id, from)) = &self.harness.last_task
            && self.can_undo_task(*from)
            && let Some(run) = runs.iter_mut().find(|run| run.id == *id)
        {
            let to = self.history.position();
            let has_text = self.history.part(*from..to).iter().any(has_text);
            (run.can_undo, run.changed) = (true, has_text.then_some((*from, to)));
        }
        let mut conversations: Vec<Conversation> = Vec::new();
        for run in &runs {
            let id = &run.conversation;
            let is_open = id == DESKTOP_ID || self.windows.get(id).is_some();
            if is_open && conversations.iter().all(|known| known.id != *id) {
                let (id, title) = (id.clone(), self.title_of(id));
                conversations.push(Conversation { id, title, ..Conversation::default() });
            }
        }
        let paused = self.harness.paused.clone();
        AgentStatus { connected: self.has_agent(), paused, conversations, runs }
    }

    /// For the app that shows the agents, while somebody looks at it.
    pub(crate) fn runs_in_detail(&self) -> Vec<Run> {
        let mut windows = self.windows.iter().filter(|window| !window.place.minimized);
        let is_shown = windows.any(|window| window.app_id == AGENTS_ID && window.source.is_none());
        if is_shown { self.agent_status().runs } else { Vec::new() }
    }

    /// Whether going back to `from` takes back what the agent did, and nothing that a person did.
    fn can_undo_task(&self, from: usize) -> bool {
        let by_person = |seq| {
            let event = self.events.iter().rfind(|event| event.seq == seq);
            event.is_some_and(|event| is_from_person(&event.message.actor))
        };
        let changes = self.history.infos();
        let since = changes.get(from..self.history.position()).unwrap_or_default();
        !since.is_empty() && !since.iter().any(|change| by_person(change.seq))
    }

    /// Takes back everything that a run changed.
    pub(crate) fn undo_run(&mut self, id: &str) -> Result<(), OsError> {
        let from = self.harness.last_task.as_ref().filter(|(last, _)| last == id);
        match from.map(|(_, from)| *from).filter(|from| self.can_undo_task(*from)) {
            Some(from) => self.travel(from),
            None => Err(OsError::Invalid(format!("there is nothing to undo for `{id}`"))),
        }
    }

    pub(super) fn add_run(&mut self, id: &str, prompt: &AgentPrompt, by_app: bool) {
        let window = self.windows.get(&prompt.window_id);
        self.harness.runs.push_back(Run {
            id: id.into(),
            conversation: prompt.window_id.clone(),
            window_id: prompt.window_id.clone(),
            window_title: self.title_of(&prompt.window_id),
            request: prompt.prompt.clone(),
            shown_in_window: by_app && window.is_some_and(|window| window.wants(DONE)),
            ..Run::default()
        });
        if self.harness.runs.len() > MAX_RUNS {
            self.harness.runs.pop_front();
        }
        self.version += 1;
    }

    pub(super) fn change_run(&mut self, id: &str, change: impl FnOnce(&mut Run)) {
        if let Some(run) = self.harness.runs.iter_mut().find(|run| run.id == id) {
            change(run);
            self.version += 1;
        }
    }

    /// A request is over. An app that shows the answer itself, as the terminal does, gets it as a
    /// message, and a scheduled task remembers it.
    pub(super) fn end_run(&mut self, id: &str, scheduled: Option<u64>, outcome: Outcome) {
        let now = (self.clock)();
        let mut answer = String::new();
        self.change_run(id, |run| {
            (run.outcome, run.ended_ms) = (outcome.clone(), Some(now));
            answer = run.reply.clone();
        });
        self.scheduled_task_ended(scheduled, outcome.clone(), answer);
        let conversation = self.harness.runs.iter().find(|run| run.id == id);
        if let Some(build) = conversation.and_then(|run| build_of(&run.window_id)) {
            let build = build.to_string();
            self.build_ended(&build, &outcome);
        }
        let run = self.harness.runs.iter().find(|run| run.id == id && run.shown_in_window);
        let Some(run) = run else { return };
        let Run { window_id, request, reply, outcome, .. } = run;
        let mut payload = json!({ "request": request, "steps": run.deeds(), "reply": reply });
        match outcome {
            Outcome::Failed(problem) => payload["problem"] = json!(problem),
            Outcome::Stopped => payload["problem"] = json!("stopped"),
            _ => {}
        }
        let message = Message::new(Actor::System, window_id, DONE, payload);
        if self.app(&message.window_id).is_some() {
            self.enqueue(message, Origin::PartOf(None));
        }
    }

    /// Removes everything from the box that is over. The agent forgets its earlier steps too, so
    /// that the next request starts fresh.
    pub(crate) fn clear_conversation(&mut self) {
        self.harness.runs.retain(|run| run.outcome.is_open());
        self.harness.threads.clear();
        self.version += 1;
    }

    /// Tells the person about a step.
    pub(super) fn show_step(&mut self, task_id: &str, call: &ToolCall, result: &ToolResult) {
        let words = self.in_words(call);
        let (label, state) = match result.ok {
            true => (words.did(), StepState::Done),
            false => (words.doing(), StepState::Failed),
        };
        let (kind, at_ms) = (words.kind, (self.clock)());
        let (input, output) = (String::new(), String::new());
        let step = RunStep { kind, label, state, at_ms, took_ms: None, input, output };
        self.change_run(task_id, |run| run.steps.push(step));
    }
}

/// The start of the first line.
pub(super) fn cut_line(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let short: String = line.chars().take(max).collect();
    if short.len() < text.len() { format!("{short}…") } else { short }
}

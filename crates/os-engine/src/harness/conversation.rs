//! What people see of the agents' work: a [`Run`] for each request, with what was done for it and the
//! answer. All of it is in the agent box and nowhere else, whatever window a request is about.

use os_core::{
    Actor, AgentStatus, Conversation, Message, Mode, OsError, Outcome, Run, RunStep, StepKind,
    StepState,
};
use serde_json::json;

use super::pages::page_of_run;
use super::{AgentPrompt, GoOn, cut_middle};
use crate::apps::AGENTS_ID;
use crate::builds::build_of;
use crate::callers::caller_of;
use crate::desktop::DESKTOP_ID;
use crate::people::answer_of;
use crate::reviews::review_of;
use crate::runtime::schedule::SCHEDULED;
use crate::runtime::{Cause, Runtime};

/// Tells an app what became of its question.
const DONE: &str = "agent_done";
/// How much of what went into a step and came out of it is on every screen, in bytes.
const SHORT: usize = 160;
/// How much of it the app that shows the agents gets, for all runs together.
const MAX_DETAILS: usize = 400_000;
const MAX_TITLE: usize = 40;

impl Runtime {
    pub(crate) fn agent_status(&self) -> AgentStatus {
        let runs: Vec<Run> = self.runs_now().map(shorten).collect();
        // The one of the desktop is always there, so that it can get a mode before the first request.
        let desktop = DESKTOP_ID.to_string();
        let works = self.matters_in_windows();
        let mut ids = vec![&desktop];
        ids.extend(works.iter().map(|(id, _)| id));
        ids.extend(self.harness.conversations.iter().map(|it| &it.id));
        ids.extend(runs.iter().filter(|run| run.parent.is_none()).map(|run| &run.conversation));
        let mut conversations: Vec<Conversation> = Vec::new();
        for id in ids {
            // Nobody can go on with a conversation about a window that is gone.
            let is_open = *id == DESKTOP_ID || id.contains(':') || self.windows.get(id).is_some();
            if is_open && conversations.iter().all(|known| known.id != *id) {
                let mut conversation = self.conversation(id);
                let window = works.iter().find(|(work, _)| work == id);
                conversation.window = window.map(|(_, window)| window.clone()).unwrap_or_default();
                conversation.can_undo_yolo = self.can_undo_yolo(&conversation);
                conversations.push(conversation);
            }
        }
        let paused = self.harness.paused.clone();
        let (connected, confined) = (self.has_agent(), self.confines);
        let front = self.windows.front().map(|window| window.id.clone());
        AgentStatus {
            connected,
            confined,
            paused,
            conversations,
            runs,
            branches: self.branches.all(),
            others: self.ready_agents(),
            ideas: self.ideas_now(),
            can_go_on: front.filter(|front| connected && self.can_go_on(front)),
        }
    }

    /// A conversation with everything that the person chose for it.
    pub(crate) fn conversation(&self, id: &str) -> Conversation {
        let known = self.harness.conversations.iter().find(|known| known.id == id).cloned();
        let request = self.harness.runs.iter().rfind(|run| run.conversation == id);
        let title = match (id.strip_prefix(SCHEDULED), request) {
            _ if let Some(matter) = self.matter_of(id) => matter.title.clone(),
            (Some(_), Some(run)) => cut_line(&run.request, MAX_TITLE),
            (_, Some(run)) if caller_of(id).is_some() => run.program.clone(),
            _ => self.title_of(id),
        };
        Conversation { id: id.into(), title, ..known.unwrap_or_default() }
    }

    /// Changes what is remembered about a conversation, also when nobody has asked anything in it.
    pub(crate) fn change_conversation(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut Conversation),
    ) -> Result<(), OsError> {
        let mut conversation = self.conversation(id);
        change(&mut conversation);
        self.harness.conversations.retain(|known| known.id != id);
        self.harness.conversations.push(conversation);
        self.version += 1;
        self.store_conversations()
    }

    /// For the app that shows the agents, while somebody looks at it. The oldest runs come without
    /// details when there is too much of them.
    pub(crate) fn runs_in_detail(&self) -> Vec<Run> {
        if !self.is_on_screen(AGENTS_ID) {
            return Vec::new();
        }
        let mut left = MAX_DETAILS;
        let mut runs: Vec<Run> = self.runs_now().collect();
        for run in runs.iter_mut().rev() {
            let size = run.steps.iter().map(|step| step.input.len() + step.output.len()).sum();
            match left.checked_sub(size) {
                Some(rest) => left = rest,
                None => (left, *run) = (0, shorten(std::mem::take(run))),
            }
        }
        runs
    }

    /// All runs, with what depends on the rest of the OS.
    fn runs_now(&self) -> impl Iterator<Item = Run> {
        self.harness.runs.iter().map(|run| {
            let mut run = run.clone();
            (run.can_undo, run.changed) = self.changes_of_run(&run.id);
            self.mark_keepable(&mut run);
            self.mark_needed(&mut run);
            run.build = self.build_from(&run.id).map(String::from);
            let is_asked = |id: &str| self.questions.iter().any(|it| it.request.run() == Some(id));
            if let Some(step) = run.steps.last_mut().filter(|it| it.state == StepState::Running)
                && is_asked(&run.id)
            {
                step.state = StepState::Asking;
            }
            run
        })
    }

    /// A run that nobody works on yet.
    pub(crate) fn new_run(&mut self, prompt: &AgentPrompt, by_app: bool) -> Run {
        let id = format!("task-{}-{}", self.last_seq(), self.next_id());
        let window = self.windows.get(&prompt.window_id);
        let conversation = prompt.conversation.clone();
        let conversation = conversation.unwrap_or_else(|| prompt.window_id.clone());
        Run {
            id,
            conversation,
            window_id: prompt.window_id.clone(),
            window_title: self.title_of(&prompt.window_id),
            request: prompt.prompt.clone(),
            shown_in_window: by_app && window.is_some_and(|window| window.wants(DONE)),
            mode: (!prompt.by_person).then_some(Mode::Ask),
            foreign: prompt.foreign.clone(),
            goes_on: prompt.goes_on.is_some(),
            brings: prompt.goes_on == Some(GoOn::Entries),
            fill: match &prompt.goes_on {
                Some(GoOn::Cells(fill)) => Some(fill.clone()),
                _ => None,
            },
            ..Run::default()
        }
    }

    pub(crate) fn add_run(&mut self, run: Run) {
        let id = run.id.clone();
        self.harness.runs.push_back(run);
        self.version += 1;
        self.forget_old_runs();
        self.store_run(&id);
    }

    pub(crate) fn change_run(&mut self, id: &str, change: impl FnOnce(&mut Run)) {
        if let Some(run) = self.harness.runs.iter_mut().find(|run| run.id == id) {
            change(run);
            self.version += 1;
        }
    }

    /// A request is over. An app that shows the answer itself, as the terminal does, gets it as a
    /// message, and a scheduled task remembers it.
    pub(super) fn end_run(&mut self, id: &str, scheduled: Option<u64>, outcome: Outcome) {
        self.forget_grants(id);
        self.end_thinking(id);
        self.mark_work_of(id);
        self.close_page(&page_of_run(id));
        let now = (self.clock)();
        let mut answer = String::new();
        self.change_run(id, |run| {
            (run.outcome, run.ended_ms) = (outcome.clone(), Some(now));
            end_open_step(run, now);
            answer = run.reply.clone();
        });
        self.store_run(id);
        self.join_steps_of(id);
        // A helper gives its answer to the run that it helps.
        if let Some(parent) = self.harness.run(id).and_then(|run| run.parent.clone()) {
            let sources = self.harness.foreign_of(id);
            self.learn(&parent, sources);
        }
        self.leave_branch(id);
        self.scheduled_task_ended(scheduled, outcome.clone(), answer);
        self.round_ended(id);
        if let Some(conversation) = self.harness.run(id).map(|run| run.conversation.clone()) {
            self.visit_ended(&conversation, &outcome);
        }
        let of_build = self.harness.run(id).and_then(|run| build_of(&run.conversation));
        if let Some(build) = of_build.map(String::from) {
            self.build_ended(&build, &outcome);
        }
        let of_answer = self.harness.run(id).and_then(|run| answer_of(&run.conversation));
        if let Some(talk) = of_answer.map(String::from) {
            self.answer_ended(&talk, &outcome);
        }
        let of_review = self.harness.run(id).and_then(|run| review_of(&run.conversation));
        if let Some(review) = of_review.map(String::from) {
            return self.review_ended(&review, &outcome);
        }
        let Some(run) = self.harness.run(id).filter(|run| run.shown_in_window) else { return };
        let Run { window_id, request, reply, outcome, .. } = run;
        let mut payload = json!({ "request": request, "steps": run.deeds(), "reply": reply });
        match outcome {
            Outcome::Failed(problem) => payload["problem"] = json!(problem),
            Outcome::Stopped => payload["problem"] = json!("stopped"),
            _ => {}
        }
        let message = Message::new(Actor::System, window_id, DONE, payload);
        if self.app(&message.window_id).is_some() {
            let sources = self.harness.foreign_of(id);
            self.mark_window(&message.window_id, &sources);
            self.enqueue(message, Cause::PartOf(None));
        }
    }
}

/// What a run was doing when it ended did not happen.
pub(super) fn end_open_step(run: &mut Run, now: u64) {
    if let Some(step) = run.steps.last_mut().filter(|step| step.state == StepState::Running) {
        (step.state, step.took_ms) = (StepState::Failed, Some(now.saturating_sub(step.at_ms)));
    }
}

/// A run for every screen, without the thinking and with only the start of everything long.
fn shorten(mut run: Run) -> Run {
    let short = |step: &mut RunStep| {
        step.input = cut_middle(&step.input, SHORT);
        let output = std::mem::take(&mut step.output);
        if step.kind != StepKind::Think {
            step.output = cut_middle(&output, SHORT);
        }
    };
    run.steps.iter_mut().for_each(short);
    run
}

/// The start of the first line.
pub(crate) fn cut_line(text: &str, max: usize) -> String {
    let line = text.lines().next().unwrap_or_default();
    let short: String = line.chars().take(max).collect();
    if short.len() < text.len() { format!("{short}…") } else { short }
}

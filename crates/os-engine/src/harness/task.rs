//! Tier 3: a task, from the request to its outcome.
//!
//! 1. [`Runtime::ask_agent`] puts the task in the queue.
//! 2. `think` shows the brain the live window and what the agent did so far.
//! 3. The brain answers with tool calls. They run one by one, and a call that a person has to
//!    allow waits for the answer.
//! 4. Back to 2, until the brain answers without calls, or with a reply as the last one.
//!
//! Nothing here waits. [`Runtime::drive_agent`] goes as far as possible and is called again
//! after every message and every finished job.

use std::collections::VecDeque;

use os_core::{AgentRequest, JournalStep, Mode, OsError, Outcome, ToolCall, ToolResult};
use serde_json::json;

use super::tools::Ran;
use super::{AgentPrompt, Harness};
use crate::builds::look::shorten_steps;
use crate::builds::{self, build_of};
use crate::desktop::{BAR_ID, DESKTOP_ID};
use crate::jobs::JobResult;
use crate::lua::local_time;
use crate::question::refusal;
use crate::runtime::Runtime;

const NO_BRAIN: &str = "No agent is connected. Choose one in Settings, on the page Agent";
const SKIPPED: &str = "did not run, because a call before it in the same answer failed";
/// How often the brain is asked for one task.
const MAX_TURNS: usize = 12;
/// How much a window's next task knows about the earlier ones.
const MAX_THREAD_STEPS: usize = 8;
const MAX_THREAD_BYTES: usize = 12_000;

pub(crate) struct Task {
    pub id: String,
    pub prompt: AgentPrompt,
    /// What the agent did in this window. The first `earlier` steps are from earlier tasks.
    history: Vec<(ToolCall, ToolResult)>,
    earlier: usize,
    pub turns: usize,
    pub since_ms: Option<u64>,
    /// The position in the history when the agent began.
    pub from: usize,
    /// The calls of the latest answer that did not run yet.
    pub calls: VecDeque<ToolCall>,
    pub waiting_for: Wait,
}

pub(crate) enum Wait {
    Nothing,
    Brain,
    /// The result of `step`, which has this ticket.
    Result {
        ticket: u64,
        step: JournalStep,
    },
    /// Everything that follows from the message of this step.
    Followed(JournalStep),
}

impl Runtime {
    /// Asks the agent something. When there is no brain, the answer says so. `by_app` tells whether
    /// an app asks, which may want the answer in its own window.
    pub(crate) fn ask_agent(
        &mut self,
        mut prompt: AgentPrompt,
        by_app: bool,
    ) -> Result<String, OsError> {
        if prompt.window_id == BAR_ID {
            prompt.window_id = DESKTOP_ID.into();
        }
        let window_id = prompt.window_id.clone();
        if window_id != DESKTOP_ID && build_of(&window_id).is_none() {
            self.windows.find_mut(&window_id)?;
        }
        if self.harness.brain.is_none() {
            let id = format!("task-{}", self.next_id());
            self.add_run(&id, &prompt, by_app);
            self.end_run(&id, prompt.scheduled, Outcome::Failed(NO_BRAIN.into()));
            return Ok(id);
        }
        // An app that asks again and again must not fill the queue.
        let same = self.harness.tasks.iter().find(|task| task.turns == 0 && task.prompt == prompt);
        if let Some(same) = same {
            return Ok(same.id.clone());
        }
        let id = format!("task-{}-{}", self.last_seq(), self.next_id());
        self.add_run(&id, &prompt, by_app);
        // A person who asks for something new gives up what they could still redo.
        if prompt.scheduled.is_none() {
            self.history.go_on();
        }
        self.harness.tasks.push_back(Task {
            id: id.clone(),
            prompt,
            history: Vec::new(),
            earlier: 0,
            turns: 0,
            since_ms: None,
            from: 0,
            calls: VecDeque::new(),
            waiting_for: Wait::Nothing,
        });
        self.tasks_changed();
        Ok(id)
    }

    /// Continues the agent's work as far as possible without waiting.
    pub(crate) fn drive_agent(&mut self) {
        let version = self.version;
        while self.advance_task() {}
        self.look_at_noticed();
        if self.version != version {
            self.settle_and_show_errors();
        }
    }

    /// Does the next thing for the first task. Returns false when there is nothing to do now.
    fn advance_task(&mut self) -> bool {
        let is_paused = self.harness.paused.is_some();
        let Some(task) = self.harness.tasks.front_mut() else { return false };
        match &task.waiting_for {
            Wait::Nothing if is_paused => return false,
            Wait::Brain => return false,
            Wait::Result { ticket, step } => {
                let (ticket, step) = (*ticket, step.clone());
                let results = self.take_results();
                let Some((_, result)) = results.into_iter().find(|(id, _)| *id == ticket) else {
                    return false;
                };
                self.finish_step(step, result);
            }
            Wait::Followed(step) => {
                let step = step.clone();
                let Some(result) = self.followed_result() else { return false };
                let result = result.map_or_else(ToolResult::error, ToolResult::ok);
                self.finish_step(step, result);
            }
            Wait::Nothing if !task.calls.is_empty() => self.run_next_call(),
            Wait::Nothing if task.turns == max_turns(task) => {
                let turns = max_turns(task);
                self.end_task(Some(format!("it was not done after {turns} turns")));
            }
            Wait::Nothing => {
                let thinks = self
                    .check_limits()
                    .and_then(|()| self.think().map_err(|error| error.to_string()));
                if let Err(problem) = thinks {
                    self.end_task(Some(problem));
                }
            }
        }
        true
    }

    /// Asks the brain what to do next, on a background thread.
    fn think(&mut self) -> Result<(), OsError> {
        let brain = self.harness.brain.clone();
        let brain = brain.ok_or_else(|| OsError::Brain("the agent was disconnected".into()))?;
        let Some(task) = self.harness.tasks.front_mut() else { return Ok(()) };
        let AgentPrompt { window_id, prompt, target, input, background, scheduled, with_copied } =
            task.prompt.clone();
        if task.turns == 0 {
            task.history = self.harness.threads.get(&window_id).cloned().unwrap_or_default();
            task.earlier = task.history.len();
            task.from = self.history.position();
            task.since_ms = Some((self.clock)());
        }
        task.turns += 1;
        task.waiting_for = Wait::Brain;
        let (task_id, mut history) = (task.id.clone(), task.history.clone());
        if build_of(&window_id).is_some() {
            shorten_steps(&mut history);
        }
        self.change_run(&task_id, |run| run.outcome = Outcome::Working);
        let look = self.look_at(&window_id)?;
        let request = AgentRequest {
            task_id: task_id.clone(),
            window_id: window_id.clone(),
            prompt,
            input,
            now: local_time((self.clock)())?,
            background: scheduled.is_some(),
            mode: Mode::default(),
            target,
            small_model: background && self.must_save(),
            copied: self.copied_text().filter(|_| with_copied).map(String::from),
            state: look.state,
            ui_tree: look.widgets,
            messages: look.messages,
            history,
        };
        self.jobs.spawn(
            move || brain.call(|brain| (brain.reason(&request, &mut |_| {}), brain.take_usage())),
            move |answer| {
                let (answer, usage) =
                    answer.unwrap_or_else(|crash| (Err(OsError::Brain(crash)), Vec::new()));
                JobResult::Answer { task_id, window_id, answer, usage }
            },
        );
        Ok(())
    }

    /// Whether the first task may ask the brain once more.
    fn check_limits(&mut self) -> Result<(), String> {
        let Some(task) = self.harness.tasks.front() else { return Ok(()) };
        let (task_id, window_id) = (task.id.clone(), task.prompt.window_id.clone());
        let (used, limit) = (self.tokens_of(&task_id), self.settings.budget.request_tokens);
        let result = match self.check_budget() {
            Ok(()) if limit > 0 && used >= limit => Err(format!(
                "this request used {used} tokens, and the limit in Settings is {limit}"
            )),
            result => result,
        };
        if result.is_err() {
            self.note_blocked(&window_id, &task_id);
        }
        result
    }

    /// The brain answered. The answer to a task that was cancelled is dropped.
    pub(crate) fn take_answer(&mut self, task_id: &str, answer: Result<Vec<ToolCall>, OsError>) {
        self.forget_single_grants();
        let task = self.harness.tasks.front_mut().filter(|task| task.id == task_id);
        let Some(task) = task else { return };
        task.waiting_for = Wait::Nothing;
        match answer {
            Err(error) => self.end_task(Some(error.to_string())),
            Ok(calls) if calls.is_empty() => {
                let mut results = task.history[task.earlier..].iter().map(|(_, result)| result);
                let failure = match results.rfind(|result| result.output != SKIPPED) {
                    None => Some("it answered without doing anything".into()),
                    Some(ToolResult { ok: true, .. }) => None,
                    // The person knows that they said no, and nothing is broken.
                    Some(result) if result.output == refusal().to_string() => None,
                    Some(ToolResult { output, .. }) => {
                        Some(output.as_str().map_or_else(|| output.to_string(), String::from))
                    }
                };
                self.end_task(failure);
            }
            Ok(calls) => task.calls = calls.into(),
        }
    }

    /// Runs one tool call. It is in the journal before it runs, so that a crash can't hide it.
    fn run_next_call(&mut self) {
        let Some((window_id, step)) = self.next_step() else { return };
        if let Err(error) = self.store.put_step(&step) {
            return self.end_task(Some(error.to_string()));
        }
        match self.run_tool(&window_id, &step.call) {
            Ok(Ran::Now(output)) => self.finish_step(step, ToolResult::ok(output)),
            Err(problem) => self.finish_step(step, ToolResult::error(problem)),
            Ok(Ran::Later(ticket)) => self.wait_for(Wait::Result { ticket, step }),
            Ok(Ran::Followed) => self.wait_for(Wait::Followed(step)),
        }
    }

    fn wait_for(&mut self, result: Wait) {
        if let Some(task) = self.harness.tasks.front_mut() {
            task.waiting_for = result;
        }
    }

    /// Takes the next call from the first task. Also returns the window of the task.
    fn next_step(&mut self) -> Option<(String, JournalStep)> {
        let task = self.harness.tasks.front_mut()?;
        let call = task.calls.pop_front()?;
        let step = (task.history.len() - task.earlier) as u32 + 1;
        let step = JournalStep { task_id: task.id.clone(), step, call, result: None };
        Some((task.prompt.window_id.clone(), step))
    }

    /// Records the result of a call for the journal and the brain. After a failure the rest of
    /// the answer doesn't run, because it was written for a world in which the call worked. The
    /// brain still gets a result for each call.
    pub(super) fn finish_step(&mut self, step: JournalStep, mut result: ToolResult) {
        result.output = super::inspect::shorten_output(&result.output);
        let task = self.harness.tasks.front_mut().filter(|task| task.id == step.task_id);
        let (is_current, failed) = (task.is_some(), !result.ok);
        if let Some(task) = task {
            task.history.push((step.call.clone(), result.clone()));
            task.waiting_for = Wait::Nothing;
        }
        self.show_step(&step.task_id, &step.call, &result);
        let said = match &step.call {
            ToolCall::Reply { text } if result.ok => Some(text.trim().to_string()),
            _ => None,
        };
        let task_id = step.task_id.clone();
        let stored = self.store.put_step(&JournalStep { result: Some(result), ..step });
        if !is_current {
            return;
        }
        if let Err(error) = stored {
            return self.end_task(Some(error.to_string()));
        }
        if let Some(said) = said {
            self.change_run(&task_id, |run| run.reply = said);
            if self.harness.tasks.front().is_some_and(|task| task.calls.is_empty()) {
                self.end_task(None);
            }
        } else if failed && let Some((_, skipped)) = self.next_step() {
            self.finish_step(skipped, ToolResult::error(SKIPPED));
        }
    }

    /// Ends the first task.
    fn end_task(&mut self, failure: Option<String>) {
        let Some(task) = self.harness.tasks.pop_front() else { return };
        let outcome = failure.map_or(Outcome::Done, Outcome::Failed);
        self.end_run(&task.id, task.prompt.scheduled, outcome);
        self.harness.last_task = Some((task.id.clone(), task.from));
        self.harness.remember(task);
        self.tasks_changed();
    }

    /// Remembers what a restart has to know.
    pub(super) fn tasks_changed(&mut self) {
        self.version += 1;
        if let Err(error) = self.save_tasks() {
            self.show_error("", error.to_string());
        }
    }
}

/// How often the brain is asked for this task.
fn max_turns(task: &Task) -> usize {
    if build_of(&task.prompt.window_id).is_some() { builds::MAX_TURNS } else { MAX_TURNS }
}

impl Harness {
    /// Keeps the last steps of a finished task for the next one in the same window. Each says
    /// for which request it was made, so that together they read as the conversation so far.
    fn remember(&mut self, task: Task) {
        let mut steps = task.history;
        for (_, result) in &mut steps[task.earlier..] {
            let output = result.output.take();
            result.output = json!({ "earlier_request": task.prompt.prompt, "output": output });
        }
        let size = |steps: &[(ToolCall, ToolResult)]| json!(steps).to_string().len();
        while steps.len() > MAX_THREAD_STEPS || size(&steps) > MAX_THREAD_BYTES {
            steps.remove(0);
        }
        self.threads.insert(task.prompt.window_id, steps);
    }
}

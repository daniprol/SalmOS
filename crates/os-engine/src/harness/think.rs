//! The questions to the large model: what it gets to see, what it does while it answers, and what
//! its answer means.

use std::sync::{Arc, Mutex, PoisonError};

use os_core::agent::FsOp;
use os_core::language::spoken;
use os_core::{
    AgentRequest, OsError, Outcome, Progress, Source, StepKind, ToolCall, ToolResult, tr, tr_with,
};
use serde_json::Value;

use super::calls::{REASON_NOT_KEPT, SKIPPED};
use super::task::Wait;
use super::{AgentPrompt, GoOn};
use crate::builds::build_of;
use crate::builds::look::shorten_steps;
use crate::jobs::JobResult;
use crate::lua::local_time;
use crate::people::answer_of;
use crate::question::refusal;
use crate::reviews::review_of;
use crate::runtime::Runtime;

/// What a brain does while it answers. It can say something many times a second, so the OS only
/// hears that there is something new, and then takes all of it.
#[derive(Clone, Default)]
pub struct News(Arc<Mutex<Vec<Progress>>>);

/// What the usual agent reads when the quick question about new entries had no useful answer.
const BRINGS: &str = "They are what the person brought to this window just now: the rows after PIPED IN, or the files that \
                      come with the request. Add an entry for each of them, and nothing else. A first row with only the \
                      names of the columns is no entry";

impl News {
    /// Returns whether the OS has to hear about it.
    fn put(&self, progress: Progress) -> bool {
        let mut news = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        news.push(progress);
        news.len() == 1
    }

    fn take(&self) -> Vec<Progress> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Runtime {
    /// Asks the brain what to do next, on a background thread.
    pub(super) fn think(&mut self, id: &str) -> Result<(), OsError> {
        if self.go_on(id)? {
            return Ok(());
        }
        if let Some(with) = self.harness.task(id).and_then(|task| task.prompt.with.clone()) {
            self.start_other(id, &with)?;
        }
        let brain = self.harness.brain_of(id);
        let brain = brain.ok_or_else(|| OsError::Brain("the agent was disconnected".into()))?;
        self.note_windows(id);
        let now = (self.clock)();
        let Some(task) = self.harness.task(id) else { return Ok(()) };
        task.turns += 1;
        task.waiting_for = Wait::Brain;
        let (task_id, mut history) = (task.id.clone(), task.history.clone());
        let AgentPrompt {
            window_id,
            prompt,
            target,
            given,
            input,
            background,
            with_copied,
            by_person,
            for_guest,
            goes_on,
            ..
        } = task.prompt.clone();
        // What the person did before has nothing to do with what they bring now.
        let brings = goes_on == Some(GoOn::Entries);
        let prompt = if brings { format!("{prompt}. {BRINGS}") } else { prompt };
        if let Some(build) = build_of(&window_id) {
            shorten_steps(self.builds.get(build)?, &mut history);
        }
        self.change_run(id, |run| {
            run.outcome = Outcome::Working;
            run.started_ms.get_or_insert(now);
        });
        self.begin_step(id, StepKind::Think, tr("Thinking").into(), String::new());
        let look = self.look_at(&window_id)?;
        let copied = self.copied_text().filter(|_| with_copied).map(String::from);
        self.learn_from_others(id);
        let is_for_others = answer_of(&window_id).is_some() || review_of(&window_id).is_some();
        let is_apart = is_for_others || build_of(&window_id).is_some();
        let is_shown = !is_apart && self.private_in(&window_id).is_none();
        let mut foreign = self.foreign_in(&window_id);
        foreign.extend(copied.as_deref().map(Source::clipboard));
        self.learn(id, foreign);
        let request = AgentRequest {
            task_id: task_id.clone(),
            window_id: window_id.clone(),
            prompt,
            input,
            now: local_time(now)?,
            language: spoken(),
            // An app of a build can be published, and with it all that its agent knew.
            about_person: if is_apart || for_guest { String::new() } else { self.about_person() },
            background: self.harness.request_of(id).is_some_and(|it| it.scheduled().is_some()),
            mode: self.harness.mode_of(Some(id)),
            on_copy: self.about_copy(id),
            target,
            given,
            small_model: background && self.must_save(),
            copied,
            just_did: if is_shown && by_person && !brings {
                self.just_did(&window_id)
            } else {
                Vec::new()
            },
            state: look.state,
            ui_tree: look.widgets,
            messages: look.messages,
            fields: look.fields,
            code: if is_shown { self.code_for_request(&window_id) } else { Vec::new() },
            desktop: if is_apart { Value::Null } else { self.others_in_brief(&window_id) },
            files: if is_apart { Vec::new() } else { self.files_in_brief(id) },
            // Neither a build nor a review nor an answer for somebody else gets to them.
            services: if is_apart { Vec::new() } else { self.tools_in_words() },
            people: if is_apart { Vec::new() } else { self.people_in_words() },
            // They say how the person wants things to be, which is not for others.
            skills: if is_for_others { Vec::new() } else { self.skills_in_words() },
            earlier: self.earlier_runs(id),
            work: self.work_for_agent(id),
            happened: self.happened_for_agent(id),
            history,
        };
        let (news, report) = (News::default(), self.jobs.reporter());
        let about = task_id.clone();
        let mut tell = move |progress| {
            if news.put(progress) {
                report(JobResult::Progress { task_id: about.clone(), news: news.clone() });
            }
        };
        self.jobs.spawn(
            move || brain.call(|brain| (brain.reason(&request, &mut tell), brain.take_usage())),
            move |answer| {
                let (answer, usage) =
                    answer.unwrap_or_else(|crash| (Err(OsError::Brain(crash)), Vec::new()));
                JobResult::Answer { task_id, window_id, answer, usage }
            },
        );
        Ok(())
    }

    /// Whether a task may ask the brain once more. Calls that are under way are not counted yet, so
    /// a few agents at once can go over a limit by what they are asking now.
    pub(crate) fn check_limits(&mut self, id: &str) -> Result<(), String> {
        let (used, limit) = (self.tokens_of(id), self.settings.budget.request_tokens);
        let result = match self.check_budget() {
            Ok(()) if limit > 0 && used >= limit => Err(tr_with(
                "this request used {used} tokens, and the limit in Settings is {limit}",
                &[("used", &used), ("limit", &limit)],
            )),
            result => result,
        };
        if result.is_err()
            && let Some(window_id) = self.harness.task(id).map(|it| it.prompt.window_id.clone())
        {
            self.note_blocked(&window_id, id);
        }
        result
    }

    /// Shows what the brain does while it answers.
    pub(crate) fn take_progress(&mut self, id: &str, news: &News) {
        let is_thinking = |task: &mut super::Task| matches!(task.waiting_for, Wait::Brain);
        if !self.harness.task(id).is_some_and(is_thinking) {
            return;
        }
        for progress in news.take() {
            // It may have reached a limit just now.
            if self.harness.task(id).is_some() {
                self.show_progress(id, progress);
            }
        }
    }

    /// The brain answered. The answer to a task that was stopped is dropped.
    pub(crate) fn take_answer(&mut self, id: &str, answer: Result<Vec<ToolCall>, OsError>) {
        self.forget_single_grants(id);
        let Some(task) = self.harness.task(id) else { return };
        task.waiting_for = Wait::Nothing;
        match answer {
            Err(error) => self.end_task(id, Some(error.to_string())),
            Ok(calls) if calls.is_empty() => {
                let mut failure = failure_of(&task.history);
                // The last call that ran, which is the one that failed.
                let last = task.history.iter().rfind(|(_, result)| result.output != SKIPPED);
                let last = last.cloned();
                if failure.is_some()
                    && last.is_some_and(|(call, result)| self.has_private_reason(&call, &result))
                {
                    failure = Some(tr(REASON_NOT_KEPT).into());
                }
                let run = self.harness.run(id);
                if failure.is_some() && run.is_some_and(|it| build_of(&it.conversation).is_some()) {
                    // The person sees what is wrong with the app. The other words are for the agent.
                    failure = Some(tr("the agent ended before the app was ready").into());
                }
                self.end_thinking(id);
                self.end_task(id, failure);
            }
            Ok(calls) => {
                task.speaks_too_early = speaks_too_early(&calls);
                task.calls = calls.into();
                self.end_thinking(id);
            }
        }
    }
}

/// Small models say "I'll compare them" beside the call that reads the second file, and that would end the request.
fn speaks_too_early(calls: &[ToolCall]) -> bool {
    let only_reads = |call: &ToolCall| {
        matches!(
            call,
            ToolCall::FsOps { op: FsOp::Read | FsOp::Look | FsOp::List | FsOp::Find, .. }
        )
    };
    let Some((ToolCall::Reply { .. }, others)) = calls.split_last() else { return false };
    !others.is_empty() && others.iter().all(only_reads)
}

/// Why a task failed whose brain has nothing more to say: its last step went wrong, or there was none.
fn failure_of(history: &[(ToolCall, ToolResult)]) -> Option<String> {
    let mut results = history.iter().map(|(_, result)| result);
    match results.rfind(|result| result.output != SKIPPED) {
        None => Some(tr("it answered without doing anything").into()),
        Some(ToolResult { ok: true, .. }) => None,
        // The person knows that they said no, and nothing is broken.
        Some(result) if result.output == refusal().to_string() => None,
        Some(ToolResult { output, .. }) => {
            Some(output.as_str().map_or_else(|| output.to_string(), String::from))
        }
    }
}

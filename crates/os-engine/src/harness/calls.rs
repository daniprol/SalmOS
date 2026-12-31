//! Carries out the tool calls of an answer, one after the other, and remembers their results.

use os_core::{JournalStep, ToolCall, ToolResult, to_translate, tr};
use serde_json::json;

use super::agent;
use super::inspect::shorten_output;
use super::pages::address_only;
use super::task::Wait;
use super::tools::Ran;
use crate::apps::BROWSER_ID;
use crate::builds::build_of;
use crate::question::refusal;
use crate::reviews::review_of;
use crate::runtime::Runtime;

/// The result of the calls after one that failed.
pub(super) const SKIPPED: &str = "did not run, because a call before it in the same answer failed";
/// Stored instead of the reason when a call for such an app failed, because it can repeat the words.
pub(super) const REASON_NOT_KEPT: &str =
    to_translate("it did not work, and the reason is not kept because it can have private words");
/// Stored instead of what an agent saw in an app such as Mail.
const NOT_KEPT: &str = "what this app shows is private, so it is not kept here";

impl Runtime {
    /// Runs one tool call. It is in the journal before it runs, so that a crash can't hide it.
    pub(super) fn run_next_call(&mut self, id: &str) {
        let Some((window_id, step)) = self.next_step(id) else { return };
        let kept = self.call_without_words(&step.call);
        if let Err(error) = self.store.put_step(&JournalStep { call: kept.clone(), ..step.clone() })
        {
            return self.end_task(id, Some(error.to_string()));
        }
        self.show_call(id, &kept);
        // Nobody else changes the files of a copy.
        let is_current = if self.edits_in_copy(id, &step.call) {
            Ok(())
        } else {
            self.check_seen(id, &step.call)
        };
        match is_current.and_then(|()| self.run_tool(id, &window_id, &step.call)) {
            Ok(Ran::Now(output)) => self.finish_step(step, ToolResult::ok(output)),
            Err(problem) => self.finish_step(step, ToolResult::error(problem)),
            Ok(Ran::Later(ticket)) => self.wait_for(id, Wait::Result { ticket, step }),
            Ok(Ran::Followed) => self.wait_for(id, Wait::Followed(step)),
            Ok(Ran::Helpers(ids)) => self.wait_for(id, Wait::Helpers { ids, step }),
        }
    }

    fn wait_for(&mut self, id: &str, result: Wait) {
        if let Some(task) = self.harness.task(id) {
            task.waiting_for = result;
        }
    }

    /// Takes the next call of a task. Also returns the window that the task is about.
    fn next_step(&mut self, id: &str) -> Option<(String, JournalStep)> {
        let task = self.harness.task(id)?;
        let call = task.calls.pop_front()?;
        let step = task.history.len() as u32 + 1;
        let step = JournalStep { task_id: task.id.clone(), step, call, result: None };
        Some((task.prompt.window_id.clone(), step))
    }

    /// Records the result of a call for the journal, the brain and the person. After a failure the
    /// rest of the answer doesn't run, because it was written for a world in which the call worked.
    /// The brain still gets a result for each call.
    pub(super) fn finish_step(&mut self, step: JournalStep, mut result: ToolResult) {
        let (id, call) = (step.task_id.clone(), step.call.clone());
        if matches!(call, ToolCall::ReadPage { .. }) {
            self.keep_page(&id, &mut result);
        }
        let run = self.harness.run(&id);
        // The files of a build or a review are not the person's, whatever their names are.
        let has_own_files = run.is_some_and(|run| {
            build_of(&run.window_id).is_some() || review_of(&run.window_id).is_some()
        });
        if !has_own_files && !self.edits_in_copy(&id, &call) {
            self.note_seen(&step, &result);
        }
        let read = match call {
            _ if has_own_files => Vec::new(),
            // By now it has everything that its helpers have read.
            ToolCall::StartAgents { .. } | ToolCall::WorkOnCopy { .. } => {
                self.harness.foreign_of(&id)
            }
            _ => self.foreign_from(&call, &mut result),
        };
        if read.iter().any(|source| !self.harness.trusts(Some(&id), source)) {
            // The person agreed before the agent read this, and it may want something else now.
            self.forget_lasting_grants(&id);
        }
        self.learn(&id, read);
        result.output = shorten_output(&result.output);
        let failed = !result.ok;
        // The task may be gone, because somebody stopped it while the tool ran.
        let task = self.harness.task(&id);
        let is_open = task.is_some();
        if let Some(task) = task {
            task.history.push((call.clone(), result.clone()));
            task.waiting_for = Wait::Nothing;
            if let Some(caller) = task.caller.clone() {
                self.answer_caller(&caller, &call, &result);
            }
        }
        // The agent has read it now, and no history does.
        if self.has_private_reason(&call, &result) {
            result.output = json!(tr(REASON_NOT_KEPT));
        } else if !failed && self.reads_private_app(&call) {
            result.output = json!(NOT_KEPT);
        }
        if !failed && matches!(call, ToolCall::ReadPage { .. }) {
            result.output = address_only(&result.output);
        }
        if result.output != SKIPPED {
            self.show_result(&id, &call, &result);
        }
        result.pictures.clear();
        let is_refused = result.output == refusal().to_string();
        let kept = self.call_without_words(&call);
        let stored = self.store.put_step(&JournalStep { call: kept, result: Some(result), ..step });
        if !is_open {
            return;
        }
        if let Err(error) = stored {
            return self.end_task(&id, Some(error.to_string()));
        }
        match call {
            ToolCall::Reply { text } if !failed => {
                self.change_run(&id, |run| run.reply = text.trim().into());
                if self.harness.task(&id).is_some_and(|task| task.calls.is_empty()) {
                    self.end_task(&id, None);
                }
            }
            ToolCall::WaitFor(round) if !failed => {
                let words = self.reply_of(&round);
                self.change_run(&id, |run| run.reply = words);
                self.end_task(&id, None);
            }
            // Whatever it wanted to do is over.
            ToolCall::LetIn { .. } if failed => self.stop_runs(|run| run.id == id),
            _ if failed => {
                self.fail_to_go_on(&id, is_refused);
                if let Some((_, skipped)) = self.next_step(&id) {
                    self.finish_step(skipped, ToolResult::error(SKIPPED));
                }
            }
            _ => {}
        }
    }

    /// A call as the journal and the history keep it: without what the agent writes for an app such as
    /// Mail.
    fn call_without_words(&self, call: &ToolCall) -> ToolCall {
        let mut kept = call.clone();
        if let ToolCall::SendMessage { window_id, msg_type, payload }
        | ToolCall::ScheduleEvent { window_id, msg_type, payload, .. } = &mut kept
            && let Some(words) = self.without_words(&agent(), window_id, msg_type, payload)
        {
            (*msg_type, *payload) = words;
        }
        kept
    }

    /// Whether a call failed with words that must not be stored.
    pub(super) fn has_private_reason(&self, call: &ToolCall, result: &ToolResult) -> bool {
        let is_fine = result.output == SKIPPED || result.output == refusal().to_string();
        let is_private = window_of(call).is_some_and(|id| self.is_private_window(id))
            || self.call_without_words(call) != *call;
        !result.ok && !is_fine && is_private
    }

    /// Whether the call shows the agent something that no history keeps: an app such as Mail, or a web
    /// page.
    fn reads_private_app(&self, call: &ToolCall) -> bool {
        let is_browser = |id| self.app(id).is_some_and(|app| app.id() == BROWSER_ID);
        window_of(call).is_some_and(|id| self.is_private_window(id) || is_browser(id))
    }
}

/// The window that a call is about.
fn window_of(call: &ToolCall) -> Option<&str> {
    match call {
        ToolCall::InspectUi { window_id, .. } => window_id.as_deref(),
        ToolCall::SendMessage { window_id, .. } | ToolCall::ScheduleEvent { window_id, .. } => {
            Some(window_id.as_str())
        }
        ToolCall::HandOver { to, .. } => Some(to.as_str()),
        _ => None,
    }
}

//! Tier 3: a task, from the request to its outcome.
//!
//! 1. [`Runtime::ask_agent`] adds the task, and a [`Run`](os_core::Run) that people can see.
//! 2. `think` shows the brain the live window and what the agent did so far.
//! 3. The brain answers with tool calls. `calls` runs them one by one, and a call that a person has
//!    to allow waits for the answer.
//! 4. Back to 2, until the brain answers without calls, or with a reply as the last one.
//!
//! Several tasks go on at the same time, but never two of the same conversation.
//!
//! Nothing here waits. [`Runtime::drive_agent`] takes every task as far as possible and is called
//! again after every message and every finished job.

use std::collections::VecDeque;

use os_core::{
    JournalStep, OsError, Outcome, Page, Round, Run, ToolCall, ToolResult, to_translate, tr,
    tr_with,
};

use super::AgentPrompt;
use super::connection::SharedBrain;
use super::follow::Followed;
use super::progress::Writing;
use super::seen::SeenByRun;
use super::seen_rows::SeenRows;
use super::trying::AppChange;
use crate::builds::build_of;
use crate::desktop::{BAR_ID, DESKTOP_ID};
use crate::other_agents::Running;
use crate::people::answer_of;
use crate::reviews::review_of;
use crate::runtime::Runtime;

const NO_BRAIN: &str =
    to_translate("No agent is connected. Choose one in Settings, on the page Agent");
/// How often the brain is asked for one task.
const MAX_TURNS: usize = 30;
/// How many brains answer at the same time. One place is only for what a person waits for, so that long
/// work can't keep them waiting.
const MAX_BRAINS: usize = 4;

/// What the harness has to know about a request until it is over.
pub(crate) struct Task {
    /// Also the id of its run.
    pub id: String,
    pub prompt: AgentPrompt,
    /// What the agent did so far.
    pub(super) history: Vec<(ToolCall, ToolResult)>,
    pub(super) turns: usize,
    /// Whether it is clear on which files it works.
    pub(super) is_prepared: bool,
    /// Its brain, and the number of that brain.
    pub(super) brain: Option<(u64, SharedBrain)>,
    /// The program of others that is its brain. It runs as long as this is here.
    pub(super) program: Option<Running>,
    /// The agent outside of SalmOS that makes the calls, see [`crate::callers`]. Then there is no brain.
    pub(super) caller: Option<String>,
    /// The calls of the latest answer that did not run yet.
    pub(crate) calls: VecDeque<ToolCall>,
    /// Whether that answer only reads files and already has words for the person, which can't know what is in them.
    pub(super) speaks_too_early: bool,
    pub(super) waiting_for: Wait,
    /// The message to an app whose consequences it waits for.
    pub(super) followed: Option<Followed>,
    /// The last error that a message of this task caused in a window. When the next message works, nobody has to
    /// see it anymore.
    pub(super) own_error: Option<String>,
    /// What the call that runs now is called when it worked, such as `Closed Notes`. Afterwards
    /// nobody knows the title of that window anymore.
    pub(super) did: String,
    pub(super) writing: Writing,
    /// The change of an app that did not pass, until one does.
    pub(super) refused: Option<AppChange>,
    /// How often it was refused only because of its looks.
    pub(super) misfits: usize,
    pub(super) seen: SeenByRun,
    pub(super) seen_rows: SeenRows,
    /// What the agent wants to wait for, until the person has agreed.
    pub(super) round: Option<Round>,
    /// Whether it heard already that a reply would end a work that is not done.
    pub(super) was_warned: bool,
    /// The web page that it read last.
    pub(super) page: Option<Page>,
}

pub(super) enum Wait {
    Nothing,
    Brain,
    /// The next call of an agent outside of SalmOS.
    Caller,
    /// The result of `step`, which has this ticket.
    Result {
        ticket: u64,
        step: JournalStep,
    },
    /// Everything that follows from the message of this step.
    Followed(JournalStep),
    /// The runs that this step started.
    Helpers {
        ids: Vec<String>,
        step: JournalStep,
    },
}

impl Runtime {
    /// Asks the agent something, and returns the id of the run. When there is no brain, the answer
    /// says so. `by_app` tells whether an app asks, which may want the answer in its own window.
    pub(crate) fn ask_agent(
        &mut self,
        mut prompt: AgentPrompt,
        by_app: bool,
    ) -> Result<String, OsError> {
        if prompt.window_id == BAR_ID {
            prompt.window_id = DESKTOP_ID.into();
        }
        // What the person says in the window of a work is about that work.
        if prompt.by_person && !by_app && prompt.conversation.is_none() {
            prompt.conversation = self.matter_in(&prompt.window_id);
        }
        let is_build = build_of(&prompt.window_id).is_some();
        let is_answer = answer_of(&prompt.window_id).is_some();
        let is_review = review_of(&prompt.window_id).is_some();
        if prompt.window_id != DESKTOP_ID && !is_build && !is_answer && !is_review {
            self.windows.find_mut(&prompt.window_id)?;
        }
        // An app that asks again and again must not fill the queue.
        let mut tasks = self.harness.tasks.iter();
        if let Some(same) = tasks.find(|task| task.turns == 0 && task.prompt == prompt) {
            return Ok(same.id.clone());
        }
        // The person may have added a server with the `salmos` command in the meantime.
        self.read_servers();
        let is_with_other = prompt.with.is_some();
        let ready = self.prepare_for_other(&mut prompt);
        let program = ready.clone().unwrap_or_default();
        let run = Run { program, ..self.new_run(&prompt, by_app) };
        let id = run.id.clone();
        self.add_run(run);
        if prompt.by_person
            && let Some(conversation) = &prompt.conversation
        {
            self.person_joined(conversation);
        }
        let is_missing = !is_with_other && self.harness.brain.is_none();
        if let Err(problem) = if is_missing { Err(tr(NO_BRAIN).into()) } else { ready } {
            self.end_run(&id, prompt.scheduled, Outcome::Failed(problem));
            return Ok(id);
        }
        // The person who asks for something new gives up what they could still redo. Nobody else can do
        // that for them, such as a guest. A build or a review changes nothing that is in the history.
        if prompt.by_person && !is_build && !is_review {
            self.history.go_on();
        }
        self.add_task(&id, prompt);
        Ok(id)
    }

    /// Lets the work on a run begin.
    pub(crate) fn add_task(&mut self, id: &str, prompt: AgentPrompt) {
        self.look_at_skills();
        let skill = self.skill_of(&prompt);
        self.harness.tasks.push(Task {
            id: id.into(),
            prompt,
            history: Vec::new(),
            turns: 0,
            is_prepared: false,
            brain: None,
            program: None,
            caller: None,
            calls: skill.into_iter().collect(),
            waiting_for: Wait::Nothing,
            followed: None,
            own_error: None,
            did: String::new(),
            writing: Writing::default(),
            seen: SeenByRun::default(),
            refused: None,
            misfits: 0,
            seen_rows: SeenRows::default(),
            round: None,
            was_warned: false,
            page: None,
            speaks_too_early: false,
        });
    }

    /// Continues the agents' work as far as possible without waiting.
    pub(crate) fn drive_agent(&mut self) {
        let version = self.version;
        let mut went_on = true;
        while went_on {
            went_on = false;
            let ids: Vec<String> = self.harness.tasks.iter().map(|task| task.id.clone()).collect();
            for id in ids {
                while self.advance_task(&id) {
                    went_on = true;
                }
            }
        }
        if self.version != version {
            self.settle_and_show_errors();
        }
    }

    /// Does the next thing for a task. Returns false when there is nothing to do now.
    fn advance_task(&mut self, id: &str) -> bool {
        let may_go_on = self.may_go_on(id);
        let brains = self.harness.thinking();
        let is_helper = self.harness.run(id).is_some_and(|run| run.parent.is_some());
        let Some(task) = self.harness.task(id) else { return false };
        match &task.waiting_for {
            Wait::Brain | Wait::Caller => return false,
            Wait::Result { ticket, step } => {
                let (ticket, step) = (*ticket, step.clone());
                let Some(result) = self.take_result(ticket) else { return false };
                self.finish_step(step, result);
            }
            Wait::Followed(step) => {
                let step = step.clone();
                let Some(result) = self.followed_result(id) else { return false };
                let result = result.map_or_else(ToolResult::error, ToolResult::ok);
                self.finish_step(step, result);
            }
            Wait::Helpers { ids, step } => {
                let (ids, step) = (ids.clone(), step.clone());
                let Some(result) = self.result_of_helpers(&ids) else { return false };
                self.finish_step(step, result);
            }
            Wait::Nothing if !may_go_on => return false,
            Wait::Nothing if !task.is_prepared => {
                task.is_prepared = true;
                self.prepare_copy(id);
            }
            Wait::Nothing if !task.calls.is_empty() => self.run_next_call(id),
            Wait::Nothing if let Some(caller) = task.caller.clone() => {
                self.take_next_of_caller(id, &caller);
            }
            Wait::Nothing if task.turns >= task.prompt.max_turns.unwrap_or(MAX_TURNS) => {
                let problem =
                    tr_with("it was not done after {count} turns", &[("count", &task.turns)]);
                self.end_task(id, Some(problem));
            }
            Wait::Nothing
                if brains >= MAX_BRAINS - usize::from(is_helper || task.prompt.background) =>
            {
                return false;
            }
            Wait::Nothing => {
                let thinks = self
                    .check_limits(id)
                    .and_then(|()| self.think(id).map_err(|error| error.to_string()));
                if let Err(problem) = thinks {
                    self.end_task(id, Some(problem));
                }
            }
        }
        true
    }

    /// Ends a task while it waits for the result of a step, because it can't go on without it.
    pub(crate) fn fail_task(&mut self, id: &str, problem: String) {
        let Some(task) = self.harness.take_task(id) else { return };
        if let Wait::Result { step, .. } = task.waiting_for {
            self.finish_step(step, ToolResult::error(&problem));
        }
        self.end_run(id, task.prompt.scheduled, Outcome::Failed(problem));
    }

    /// Ends a task on its own.
    pub(crate) fn end_task(&mut self, id: &str, failure: Option<String>) {
        let Some(task) = self.harness.take_task(id) else { return };
        let outcome = failure.map_or(Outcome::Done, Outcome::Failed);
        self.end_run(id, task.prompt.scheduled, outcome);
    }
}

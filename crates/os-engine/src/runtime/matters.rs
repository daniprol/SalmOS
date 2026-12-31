//! Work of the agent that goes on for days or weeks, see [`os_core::matter`].
//!
//! 1. The agent ends a request with the tool `wait_for`, and the person agrees to what may wake it. Only then there is
//!    a [`Matter`]: an agent never gives itself work.
//! 2. `waking` watches the clock, the files and what apps tell. That is plain code, and no model.
//! 3. When something happens, the agent gets a new round in the conversation `matter:3`. It always asks, as somebody who
//!    works alone, and it still knows whose words it has read.
//! 4. The round ends with `wait_for` again, or with a reply, and then the work is over.
//!
//! The person follows it in a `window`, and can say something, pause and stop there. Whatever the agent has to know for
//! the next round is in the matter, because a conversation keeps only its latest requests.

mod waking;
mod window;

pub(crate) use window::WORK_PART;

use os_core::{
    Happened, Matter, MatterEvent, MatterState, Message, Mode, OsError, Outcome, Round, Run, Wait,
    tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Runtime;
use crate::desktop::DESKTOP_ID;
use crate::harness::{AgentPrompt, cut_line};
use crate::history::Author;
use crate::lua::local_time;
use crate::origin::add_all;

/// The name of the works among the store's values.
const MATTERS: &str = "matters";
/// The conversation of a work is this and its number.
pub(crate) const MATTER: &str = "matter:";
/// How many the agent can have at once, and how many that are over stay in the list.
const MAX_OPEN: usize = 20;
const MAX_OVER: usize = 20;
const MAX_EVENTS: usize = 200;
const MAX_TITLE: usize = 40;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Matters {
    /// A number is never used twice, because the runs of an old one may still be there.
    last_id: u64,
    pub all: Vec<Matter>,
    /// The minute for which the clock was looked at.
    #[serde(skip)]
    minute: u64,
}

impl Matters {
    fn find(&mut self, id: u64) -> Option<&mut Matter> {
        self.all.iter_mut().find(|matter| matter.id == id)
    }

    fn forget_old(&mut self) {
        let is_over = |matter: &Matter| matter.state == MatterState::Over;
        while self.all.iter().filter(|it| is_over(it)).count() > MAX_OVER {
            if let Some(oldest) = self.all.iter().position(is_over) {
                self.all.remove(oldest);
            }
        }
    }
}

/// The number in the conversation of a work.
pub(crate) fn matter_id(conversation: &str) -> Option<u64> {
    conversation.strip_prefix(MATTER)?.parse().ok()
}

fn note(matter: &mut Matter, at_ms: u64, what: Happened) {
    matter.events.push(MatterEvent { at_ms, what });
    let too_many = matter.events.len().saturating_sub(MAX_EVENTS);
    matter.events.drain(..too_many);
}

impl Runtime {
    pub(super) fn load_matters(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(MATTERS)?;
        self.matters =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_matters(&mut self) {
        self.version += 1;
        self.matters.forget_old();
        if let Err(error) = self.store.set_value(MATTERS, &json!(self.matters)) {
            self.show_error("", error.to_string());
        }
    }

    /// The work that a conversation is about.
    pub(crate) fn matter_of(&self, conversation: &str) -> Option<&Matter> {
        let id = matter_id(conversation)?;
        self.matters.all.iter().find(|matter| matter.id == id)
    }

    /// The conversation about the work that a window shows. What the person says there is about it.
    pub(crate) fn matter_in(&self, window_id: &str) -> Option<String> {
        let window = self.window_around(window_id).unwrap_or(window_id);
        self.windows.get(window)?;
        let matter = self.matters.all.iter().rfind(|matter| matter.window == window)?;
        Some(format!("{MATTER}{}", matter.id))
    }

    /// Whether this is an agent that goes on with a work while the person does something else. Then a window waits in the
    /// taskbar and never covers what they do.
    pub(crate) fn works_alone(&self, by: &Author) -> bool {
        let run = by.run.as_ref().and_then(|id| self.harness.request_of(id));
        run.is_some_and(|run| matter_id(&run.conversation).is_some() && run.mode == Some(Mode::Ask))
    }

    /// The conversations of all works whose window is open, each with that window.
    pub(crate) fn matters_in_windows(&self) -> Vec<(String, String)> {
        let windows = self.matters.all.iter().map(|matter| &matter.window);
        let mut known: Vec<(String, String)> =
            windows.filter_map(|it| Some((self.matter_in(it)?, it.clone()))).collect();
        // Two works can have the same window, and then the later one is meant.
        known.dedup();
        known
    }

    pub(crate) fn can_begin_matter(&self) -> Result<(), OsError> {
        let open = self.matters.all.iter().filter(|it| it.state != MatterState::Over).count();
        if open >= MAX_OPEN {
            return Err(OsError::Invalid(format!("you work on {open} things already")));
        }
        Ok(())
    }

    /// The person agreed to what the agent waits for, or did so before. Ends the round of this run.
    pub(crate) fn begin_waiting(&mut self, run_id: &str, round: Round) -> Result<(), OsError> {
        let Some(run) = self.harness.run(run_id).filter(|run| run.outcome.is_open()).cloned()
        else {
            return Err(OsError::Invalid("the agent does not work on this any more".into()));
        };
        let now = (self.clock)();
        let files = self.looks_of_files(&round.waits);
        let known = self.matter_of(&run.conversation).map(|matter| matter.id);
        let id = match known {
            Some(id) => id,
            None => {
                self.can_begin_matter()?;
                self.matters.last_id += 1;
                let id = self.matters.last_id;
                let goal = run.request.trim().to_string();
                let title = match round.title.trim() {
                    "" => cut_line(&goal, MAX_TITLE),
                    title => cut_line(title, MAX_TITLE),
                };
                let mut matter = Matter { id, title, goal, began_ms: now, ..Matter::default() };
                note(&mut matter, now, Happened::Began);
                self.matters.all.push(matter);
                id
            }
        };
        let Some(matter) = self.matters.find(id) else { return Ok(()) };
        note_run(matter, &run, now);
        let given = matter.given.min(matter.woken_by.len());
        matter.woken_by.drain(..given);
        matter.given = 0;
        matter.agreed.extend(matter.new_waits(&round.waits));
        if !round.steps.is_empty() {
            matter.steps = round.steps;
        }
        (matter.waits, matter.files, matter.note) = (round.waits, files, round.note);
        matter.needs = round.needs.trim().into();
        matter.state = MatterState::Waiting;
        matter.waits_since = run_id.into();
        if !matter.needs.is_empty() {
            matter.said.clone_from(&matter.needs);
            note(matter, now, Happened::Asked { what: matter.needs.clone() });
        }
        self.show_matter_in(id, &round.window_id, run_id);
        self.tell_need(id, run.mode.is_some());
        self.save_matters();
        Ok(())
    }

    /// A request in the conversation of a work begins. The person is there, so the agent may go on alone again later.
    pub(crate) fn person_joined(&mut self, conversation: &str) {
        let now = (self.clock)();
        let matter = matter_id(conversation).and_then(|id| self.matters.find(id));
        let Some(matter) = matter else { return };
        (matter.rounds, matter.state) = (0, MatterState::Working);
        note(matter, now, Happened::Answered);
        self.save_matters();
    }

    /// A run is over. When it did not say what it waits for, the work can't just go on.
    pub(crate) fn round_ended(&mut self, run_id: &str) {
        let Some(run) = self.harness.run(run_id).filter(|run| run.parent.is_none()).cloned() else {
            return;
        };
        let now = (self.clock)();
        let id = matter_id(&run.conversation);
        let is_over = |it: &&mut Matter| it.waits_since == run.id || it.state == MatterState::Over;
        let Some(matter) = id.and_then(|id| self.matters.find(id)).filter(|it| !is_over(it)) else {
            return;
        };
        note_run(matter, &run, now);
        matter.given = 0;
        let by_person = run.mode != Some(Mode::Ask);
        match &run.outcome {
            Outcome::Failed(problem) => {
                (matter.state, matter.needs) = (MatterState::Paused, problem.clone());
                note(matter, now, Happened::Failed { problem: problem.clone() });
            }
            // They only stopped the answer to what they just said.
            Outcome::Stopped if by_person => matter.state = MatterState::Waiting,
            Outcome::Stopped => {
                matter.state = MatterState::Paused;
                note(matter, now, Happened::Paused);
            }
            _ => {
                matter.said.clone_from(&run.reply);
                if by_person && matter.steps.iter().any(|step| !step.done) {
                    matter.state = MatterState::Waiting;
                } else {
                    (matter.state, matter.needs) = (MatterState::Over, String::new());
                    matter.waits.clear();
                    matter.woken_by.clear();
                    note(matter, now, Happened::Ended);
                }
            }
        }
        let id = matter.id;
        self.tell_need(id, !by_person);
        self.save_matters();
    }

    /// What the person decides about a work: `os.matter` and `os.answer_matter`.
    pub(crate) fn change_matter(&mut self, message: &Message) -> Result<(), OsError> {
        let id = message.payload.get("id");
        let id = id.and_then(|id| id.as_u64().or_else(|| id.as_str()?.parse().ok()));
        let id = id.ok_or_else(|| OsError::Invalid("the message needs `id`".into()))?;
        let unknown = || OsError::Invalid("there is no such work".into());
        let conversation = format!("{MATTER}{id}");
        let now = (self.clock)();
        self.matters.find(id).ok_or_else(unknown)?;
        if message.msg_type == "os.answer_matter" {
            let words = message.text("value").map(str::trim).filter(|words| !words.is_empty());
            let words = words.ok_or_else(|| OsError::Invalid("the answer is empty".into()))?;
            let prompt = AgentPrompt {
                window_id: DESKTOP_ID.into(),
                conversation: Some(conversation),
                prompt: words.into(),
                by_person: true,
                with_copied: true,
                ..AgentPrompt::default()
            };
            self.ask_agent(prompt, false)?;
            self.matters.find(id).ok_or_else(unknown)?.needs.clear();
            self.save_matters();
            return Ok(());
        }
        let what = message.text("do").or_else(|| message.text("arg")).unwrap_or_default();
        match what {
            "show" => return self.open_matter(id, false),
            "resume" => {
                let matter = self.matters.find(id).ok_or_else(unknown)?;
                if matter.state != MatterState::Paused {
                    return Ok(());
                }
                (matter.rounds, matter.state) = (0, MatterState::Waiting);
                matter.needs.clear();
                note(matter, now, Happened::WentOn);
                // It has nothing left to wait for, for example after a problem at the start.
                if matter.waits.is_empty() && matter.woken_by.is_empty() {
                    self.start_round(id)?;
                }
            }
            "pause" | "stop" => {
                self.stop_runs(|run| run.conversation == conversation);
                let matter = self.matters.find(id).ok_or_else(unknown)?;
                let (state, event) = match what {
                    "stop" => (MatterState::Over, Happened::Ended),
                    _ => (MatterState::Paused, Happened::Paused),
                };
                if matter.state != state {
                    matter.state = state;
                    note(matter, now, event);
                }
                if state == MatterState::Over {
                    matter.needs.clear();
                    matter.waits.clear();
                }
            }
            other => {
                let problem = format!("`do` is show, pause, resume or stop, and not `{other}`");
                return Err(OsError::Invalid(problem));
            }
        }
        self.save_matters();
        Ok(())
    }

    /// Gives the agent a new round, because something happened or the person wants it to go on.
    fn start_round(&mut self, id: u64) -> Result<(), OsError> {
        /// Then the person has a look first, whatever happens.
        const MAX_ROUNDS: usize = 10;
        let now = (self.clock)();
        let Some(matter) = self.matters.find(id) else { return Ok(()) };
        if matter.rounds >= MAX_ROUNDS {
            matter.state = MatterState::Paused;
            matter.needs = tr_with(
                "The agent went on {count} times without you. Look at what it did, and let it go on",
                &[("count", &matter.rounds)],
            );
            note(matter, now, Happened::Paused);
            self.tell_need(id, true);
            self.save_matters();
            return Ok(());
        }
        matter.rounds += 1;
        matter.state = MatterState::Working;
        for wait in matter.woken_by.clone() {
            note(matter, now, Happened::Woke { wait });
        }
        let prompt = AgentPrompt {
            window_id: DESKTOP_ID.into(),
            conversation: Some(format!("{MATTER}{id}")),
            prompt: matter.goal.clone(),
            background: true,
            foreign: matter.foreign.clone(),
            ..AgentPrompt::default()
        };
        self.save_matters();
        self.ask_agent(prompt, false).map(|_| ())
    }

    /// What this wait is about, for people.
    pub(crate) fn wait_in_words(&self, wait: &Wait) -> String {
        let title = match wait {
            Wait::Told { app, .. } => self.title_of_app(app),
            _ => String::new(),
        };
        wait.in_words(&title)
    }

    /// What happened that no round has worked on yet. The agent knows about it from now on.
    pub(crate) fn give_news(&mut self, conversation: &str) -> Vec<Wait> {
        let matter = matter_id(conversation).and_then(|id| self.matters.find(id));
        let Some(matter) = matter else { return Vec::new() };
        matter.given = matter.woken_by.len();
        matter.woken_by.clone()
    }

    /// For the agent of a conversation: the work with its own note.
    pub(crate) fn matter_for_agent(&self, conversation: &str) -> Value {
        let Some(matter) = self.matter_of(conversation) else { return Value::Null };
        json!({
            "goal": matter.goal,
            "began": local_time(matter.began_ms).unwrap_or_default(),
            "steps": matter.steps,
            "note": matter.note,
            "you_told_the_person": matter.said,
            "you_wait_for": matter.waits,
            "window": matter.window,
        })
    }
}

/// Remembers what a run did for a work, and whose words it has read.
fn note_run(matter: &mut Matter, run: &Run, now: u64) {
    for deed in run.deeds() {
        note(matter, now, Happened::Did { what: deed.into() });
    }
    add_all(&mut matter.foreign, run.foreign.clone());
    if !run.plan.is_empty() {
        matter.steps.clone_from(&run.plan);
    }
}

/// The messages with which the person decides about a work.
pub(crate) fn decides_about_matters(msg_type: &str) -> bool {
    matches!(msg_type, "os.matter" | "os.answer_matter")
}

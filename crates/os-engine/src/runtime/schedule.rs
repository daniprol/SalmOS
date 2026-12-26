//! Scheduled tasks: requests that the agent gets at a certain time, also when nobody is there.
//!
//! The agent gets no rights from that. Whatever has to be allowed waits for the person, and a task
//! that still waits is not started a second time. Only a person makes, changes and starts tasks. An
//! agent can ask for it, and then the question shows all of it.

use os_core::Outcome;
use os_core::{
    Actor, Command, LastRun, Message, OsError, Plan, Repeat, ScheduledTask, tr, tr_with,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Runtime;
use crate::desktop::DESKTOP_ID;
use crate::harness::AgentPrompt;
use crate::lua::next_time;
use crate::origin::{add_all, carried};

/// The name of the tasks among the store's values.
const SCHEDULE: &str = "schedule";
const MAX_TASKS: usize = 50;

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Schedule {
    /// A number is never used twice, because a task that was deleted may still be running.
    last_id: u64,
    pub tasks: Vec<ScheduledTask>,
}

impl Runtime {
    pub(super) fn load_schedule(&mut self) -> Result<(), OsError> {
        let saved = self.store.value(SCHEDULE)?;
        self.schedule =
            saved.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        Ok(())
    }

    fn save_schedule(&mut self) -> Result<(), OsError> {
        self.version += 1;
        self.store.set_value(SCHEDULE, &json!(self.schedule))
    }

    /// The four messages about tasks. They come from the person, or the person said yes to them.
    pub(crate) fn change_schedule(&mut self, message: &Message) -> Result<(), OsError> {
        let change = self.schedule.read(&message.msg_type, &message.payload)?;
        let now = (self.clock)();
        match change {
            Change::Set { id, plan } => {
                let next_ms = Some(next_time(now, &plan)?);
                let foreign = carried(&message.payload);
                match self.schedule.tasks.iter_mut().find(|task| Some(task.id) == id) {
                    Some(task) => {
                        (task.plan, task.next_ms) = (plan, next_ms.filter(|_| task.on));
                        add_all(&mut task.foreign, foreign);
                    }
                    None => {
                        self.schedule.last_id += 1;
                        let id = self.schedule.last_id;
                        self.schedule.tasks.push(ScheduledTask {
                            id,
                            plan,
                            on: true,
                            next_ms,
                            last: None,
                            foreign,
                        });
                    }
                }
            }
            Change::Switch { id, on } => {
                if let Some(task) = self.schedule.find(id) {
                    task.on = on;
                    task.next_ms = if on { Some(next_time(now, &task.plan)?) } else { None };
                }
            }
            Change::Remove { id } => {
                self.schedule.tasks.retain(|task| task.id != id);
                self.forget_conversation(&format!("{SCHEDULED}{id}"));
            }
            Change::Run { id } => self.start_scheduled(id)?,
        }
        self.save_schedule()
    }

    /// Whether a command about a task can work, so that the person is not asked in vain.
    pub(crate) fn check_schedule(&self, command: &Command) -> Result<(), OsError> {
        match command {
            Command::Send { msg_type, payload, .. } if changes_schedule(msg_type) => {
                self.schedule.read(msg_type, payload).map(|_| ())
            }
            _ => Ok(()),
        }
    }

    /// Starts what is due. What was missed while SalmOS was closed runs once, and not once for every
    /// time that it was missed.
    pub(super) fn run_due_tasks(&mut self) {
        let now = (self.clock)();
        let is_due = |task: &&ScheduledTask| task.next_ms.is_some_and(|next| next <= now);
        let due: Vec<u64> = self.schedule.tasks.iter().filter(is_due).map(|it| it.id).collect();
        if due.is_empty() {
            return;
        }
        let mut result = Ok(());
        for id in due {
            if let Some(task) = self.schedule.find(id) {
                task.on = task.plan.repeat != Repeat::Once;
                task.next_ms = if task.on { next_time(now, &task.plan).ok() } else { None };
            }
            result = result.and(self.start_scheduled(id));
        }
        if let Err(error) = result.and(self.save_schedule()) {
            self.show_error("", error.to_string());
        }
    }

    /// Gives a task to the agent, unless it is still at it.
    fn start_scheduled(&mut self, id: u64) -> Result<(), OsError> {
        let at_ms = (self.clock)();
        if self.has_scheduled_task(id) {
            return Ok(());
        }
        let Some(task) = self.schedule.find(id) else { return Ok(()) };
        task.last = Some(LastRun { at_ms, outcome: Outcome::Waiting, reply: String::new() });
        let (prompt, foreign) = (task.plan.prompt.clone(), task.foreign.clone());
        let details = json!({ "id": id, "prompt": prompt });
        self.log(Message::new(Actor::System, DESKTOP_ID, "os.scheduled", details))?;
        let prompt = AgentPrompt {
            window_id: DESKTOP_ID.into(),
            conversation: Some(format!("{SCHEDULED}{id}")),
            prompt,
            background: true,
            scheduled: Some(id),
            foreign,
            ..AgentPrompt::default()
        };
        self.ask_agent(prompt, false).map(|_| ())
    }

    /// Notes how a task went. Requests that a person typed have no id.
    pub(crate) fn scheduled_task_ended(&mut self, id: Option<u64>, how: Outcome, reply: String) {
        let last = id.and_then(|id| self.schedule.find(id)).and_then(|task| task.last.as_mut());
        let Some(last) = last else { return };
        (last.outcome, last.reply) = (how, reply);
        if let Err(error) = self.save_schedule() {
            self.show_error("", error.to_string());
        }
    }
}

/// The conversation of a scheduled task is this and its number.
pub(crate) const SCHEDULED: &str = "schedule:";

/// A message about tasks, once it is clear that it can work.
enum Change {
    Set { id: Option<u64>, plan: Plan },
    Switch { id: u64, on: bool },
    Remove { id: u64 },
    Run { id: u64 },
}

impl Schedule {
    fn find(&mut self, id: u64) -> Option<&mut ScheduledTask> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }

    fn read(&self, msg_type: &str, payload: &Value) -> Result<Change, OsError> {
        let id = id_in(payload);
        if id.is_some_and(|id| self.tasks.iter().all(|task| task.id != id)) {
            return Err(OsError::Invalid("there is no such task".into()));
        }
        if msg_type == "os.schedule" {
            let plan: Plan = serde_json::from_value(payload.clone())
                .map_err(|error| OsError::Invalid(format!("this is no task: {error}")))?;
            plan.check()?;
            if id.is_none() && self.tasks.len() >= MAX_TASKS {
                return Err(OsError::Invalid(tr_with(
                    "there are {count} tasks already",
                    &[("count", &MAX_TASKS)],
                )));
            }
            return Ok(Change::Set { id, plan });
        }
        let id = id.ok_or_else(|| OsError::Invalid("the message needs `id`".into()))?;
        Ok(match msg_type {
            "os.schedule_switch" => {
                let on = payload["checked"].as_bool();
                let on =
                    on.ok_or_else(|| OsError::Invalid("the message needs `checked`".into()))?;
                Change::Switch { id, on }
            }
            "os.unschedule" => Change::Remove { id },
            _ => Change::Run { id },
        })
    }

    /// What a message about a task would do, to go after `wants to`, and all about the task.
    pub fn in_words(&self, msg_type: &str, payload: &Value) -> (String, String) {
        let details = |plan: &Plan| format!("{}: {}", plan.when(), plan.prompt);
        let known = id_in(payload).and_then(|id| self.tasks.iter().find(|task| task.id == id));
        let known = known.map(|task| details(&task.plan)).unwrap_or_default();
        let what = match msg_type {
            "os.schedule" => {
                let plan: Plan = serde_json::from_value(payload.clone()).unwrap_or_default();
                let new = tr_with(
                    "{task}\nIt runs also when you are not there.",
                    &[("task", &details(&plan))],
                );
                return if known.is_empty() {
                    (tr("give itself a task").into(), new)
                } else {
                    (
                        tr("change a scheduled task").into(),
                        tr_with("From {known}\nTo {new}", &[("known", &known), ("new", &new)]),
                    )
                };
            }
            "os.schedule_switch" if payload["checked"] == true => tr("turn on a scheduled task"),
            "os.schedule_switch" => tr("turn off a scheduled task"),
            "os.unschedule" => tr("delete a scheduled task"),
            _ => tr("start a scheduled task now"),
        };
        (what.into(), known)
    }
}

/// The number of a task, also from a widget or a model that sent it as text.
fn id_in(payload: &Value) -> Option<u64> {
    let id = payload.get("id").or_else(|| payload.get("arg"))?;
    id.as_u64().or_else(|| id.as_str()?.parse().ok())
}

/// The messages about scheduled tasks.
pub(crate) fn changes_schedule(msg_type: &str) -> bool {
    let all = ["os.schedule", "os.schedule_switch", "os.unschedule", "os.run_scheduled"];
    all.contains(&msg_type)
}

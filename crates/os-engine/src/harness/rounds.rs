//! The rounds of a work that takes days or weeks: the tool `wait_for` that ends them, and what the agent gets to know
//! when it wakes up. The work itself is in [`crate::runtime::matters`].

use os_core::{Command, Mode, OsError, Round, Wait, tr_with};
use serde_json::{Value, json};

use super::tools::Ran;
use crate::builds::build_of;
use crate::desktop::DESKTOP_ID;
use crate::lua::local_times;
use crate::people::answer_of;
use crate::reviews::review_of;
use crate::runtime::Runtime;

impl Runtime {
    /// `wait_for`. The person agrees the first time, and to every new sender, event and file. A day needs no new yes.
    pub(super) fn wait_for_tool(&mut self, id: &str, mut round: Round) -> Result<Ran, String> {
        self.check_round(id, &mut round).map_err(|error| error.to_string())?;
        let known = self.harness.run(id).and_then(|run| self.matter_of(&run.conversation));
        let to_ask = match known {
            Some(matter) => matter.new_waits(&round.waits),
            None => round.waits.clone(),
        };
        if to_ask.is_empty() {
            self.begin_waiting(id, round).map_err(|error| error.to_string())?;
            return Ok(Ran::Now(json!("SalmOS wakes you then")));
        }
        let when: Vec<String> = to_ask.iter().map(|wait| self.wait_in_words(wait)).collect();
        // The note can have words of a letter, and the log keeps what a command says. So it stays here.
        if let Some(task) = self.harness.task(id) {
            task.round = Some(round);
        }
        let command = Command::Send {
            window_id: Some(DESKTOP_ID.into()),
            msg_type: "os.wait_for".into(),
            payload: json!({ "run": id, "when": when }),
        };
        self.start_command(id, DESKTOP_ID, command)
    }

    /// The person said yes.
    pub(crate) fn agreed_to_wait(&mut self, id: &str) -> Result<(), OsError> {
        let round = self.harness.task(id).and_then(|task| task.round.take());
        let round = round.ok_or_else(|| OsError::Invalid("this agent waits for nothing".into()))?;
        self.begin_waiting(id, round)
    }

    fn check_round(&self, id: &str, round: &mut Round) -> Result<(), OsError> {
        let wrong = |words: &str| Err(OsError::Invalid(words.into()));
        let Some(run) = self.harness.run(id) else { return wrong("this request is over") };
        let is_known = self.matter_of(&run.conversation).is_some();
        let is_apart = build_of(&run.window_id).is_some()
            || answer_of(&run.window_id).is_some()
            || review_of(&run.window_id).is_some();
        if run.parent.is_some() || is_apart || run.branch.is_some() {
            return wrong("you can't wait here. Say with `reply` what is still open");
        }
        // An agent never gives itself work.
        if !is_known && run.mode == Some(Mode::Ask) {
            return wrong("only the person can begin work that goes on by itself");
        }
        if !is_known {
            self.can_begin_matter()?;
        }
        let now = local_times(&[(self.clock)()])?.pop().unwrap_or_default();
        round.check(&now)?;
        round.waits.iter().try_for_each(|wait| self.check_wait(wait))?;
        if !round.window_id.is_empty() && !self.is_window_for_matter(&round.window_id) {
            return wrong("`window_id` is only for a window that you made for this work");
        }
        if round.steps.is_empty() {
            round.steps.clone_from(&run.plan);
        }
        Ok(())
    }

    /// What the agent box shows as the answer of a round.
    pub(super) fn reply_of(&self, round: &Round) -> String {
        if !round.needs.trim().is_empty() {
            return round.needs.trim().into();
        }
        let when: Vec<String> = round.waits.iter().map(|wait| self.wait_in_words(wait)).collect();
        tr_with("It goes on when: {when}", &[("when", &when.join(" · "))])
    }

    /// A small model says "I drafted an answer" and forgets that somebody still has to write back. It hears that once.
    pub(super) fn warning_before_end(&mut self, id: &str) -> Option<String> {
        let run = self.harness.run(id)?;
        let matter = self.matter_of(&run.conversation)?;
        let by_person = run.mode != Some(Mode::Ask);
        let steps = if run.plan.is_empty() { &matter.steps } else { &run.plan };
        let open = steps.iter().find(|step| !step.done)?.text.clone();
        let task = self.harness.task(id)?;
        // Another call of the same answer can still come.
        if !task.calls.is_empty() || std::mem::replace(&mut task.was_warned, true) {
            return None;
        }
        let end = if by_person {
            "If you only answered a question, reply once more, and the work goes on waiting as before. If the work is \
             over, mark all its steps as done with `plan` and then reply"
        } else {
            "When the work is really over, mark what is done with `plan` and reply once more"
        };
        Some(format!(
            "the person did not get these words yet, because they would end the work, and this is not done: `{open}`. \
             When somebody has to answer or a day has to come first, end with `wait_for` instead, and say in `needs` \
             what the person has to do now. {end}"
        ))
    }

    pub(super) fn work_for_agent(&self, id: &str) -> Value {
        let run = self.harness.request_of(id);
        run.map_or(Value::Null, |run| self.matter_for_agent(&run.conversation))
    }

    /// What woke the agent. From now on it knows about that, and only what comes later wakes it again.
    pub(super) fn happened_for_agent(&mut self, id: &str) -> Value {
        let run = self.harness.run(id).filter(|run| run.parent.is_none());
        let Some(conversation) = run.map(|run| run.conversation.clone()) else {
            return Value::Null;
        };
        let happened = self.give_news(&conversation);
        let only_time = happened.iter().all(|wait| matches!(wait, Wait::Day { .. }));
        match happened.len() {
            0 => Value::Null,
            _ if only_time => json!({
                "waited_until": happened,
                "note": "nothing else that you wait for has happened",
            }),
            _ => json!(happened),
        }
    }
}

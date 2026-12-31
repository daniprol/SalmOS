//! The agent's messages to apps. A click may start a command that takes a while or that a person
//! has to allow, and only then the app has its answer. So the agent waits for everything that
//! follows from its message, and never looks at a window that is still empty.

use os_core::{Message, OsError};
use serde_json::{Value, json};

use super::agent;
use super::brief;
use super::inspect::private_note;
use super::tools::Ran;
use crate::effects::Request;
use crate::handing::entry_message;
use crate::history::Step;
use crate::runtime::{Cause, Runtime};

/// A model that begins to click in Files needs twenty turns for what `fs_ops` does in two.
const NOT_FOR_AGENTS: &str = "This app is for the person. If you have to do something with files, use `fs_ops`: \
                              all of it in one answer, with one call for each file";

/// A message from the agent to an app, until everything that followed from it is done.
pub(super) struct Followed {
    window_id: String,
    /// The event of the message.
    pub seq: u64,
    /// What the window showed before. Without it, a second error with the same text can be
    /// noticed.
    old_error: Option<String>,
    /// Why a command of the app did not happen. The window doesn't show when a person said no.
    failure: Option<String>,
}

impl Runtime {
    /// Sends a message. An `os.` message is done at once, and one for an app is followed.
    pub(super) fn send_message(&mut self, id: &str, message: Message) -> Result<Ran, String> {
        let run = Some(id.to_string());
        if message.msg_type.starts_with("os.") {
            let opens = matches!(&*message.msg_type, "os.open" | "os.view");
            self.perform(message, run).map_err(|error| self.explain(error))?;
            let opened = self.windows.front().filter(|_| opens);
            let Some(opened) = opened.map(|window| window.id.clone()) else {
                return Ok(Ran::Now(json!("done")));
            };
            let mut output = json!({ "opened": opened });
            self.add_look(&opened, &mut output);
            if self.windows.get(&opened).is_some_and(|window| window.app_id == "files") {
                output["note"] = json!(NOT_FOR_AGENTS);
            }
            return Ok(Ran::Now(output));
        }
        self.follow(id, &message.window_id, self.last_seq() + 1);
        match self.perform(message, run) {
            Ok(()) => Ok(Ran::Followed),
            Err(error) => {
                let followed = self.outcome(id);
                Err(followed.err().unwrap_or_else(|| self.explain(error)))
            }
        }
    }

    /// Gives an app one message for each entry. All that follows from them is one step.
    pub(super) fn send_entries(
        &mut self,
        id: &str,
        window_id: &str,
        message: &str,
        entries: Vec<Value>,
        step: Step,
    ) -> Result<Ran, String> {
        self.follow(id, window_id, step.seq);
        for entry in entries {
            let message = entry_message(&agent(), window_id, message, entry);
            let message = self.for_part(message).map_err(|error| error.to_string())?;
            self.enqueue(message, Cause::Handed(step.clone()));
        }
        self.settle().map_err(|error| error.to_string())?;
        Ok(Ran::Followed)
    }

    /// From now on the task waits for everything that follows from the event `seq`.
    fn follow(&mut self, id: &str, window_id: &str, seq: u64) {
        let window_id = self.who_hears(window_id);
        let window = self.windows.get_mut(&window_id);
        let followed = Followed {
            window_id,
            seq,
            old_error: window.and_then(|window| window.error.take()),
            failure: None,
        };
        if let Some(task) = self.harness.task(id) {
            let mut followed = followed;
            let own = task.own_error.take();
            followed.old_error = followed.old_error.filter(|error| own.as_ref() != Some(error));
            task.followed = Some(followed);
        }
    }

    /// What came of the message that the agent follows: the app's new state, a new error, or a
    /// person's no. `None` while something that followed from it is still going on.
    pub(super) fn followed_result(&mut self, id: &str) -> Option<Result<Value, String>> {
        let seq = self.harness.task(id)?.followed.as_ref().map(|followed| followed.seq);
        let is_open = seq.is_some_and(|seq| self.is_open(seq));
        (!is_open).then(|| self.outcome(id))
    }

    fn outcome(&mut self, id: &str) -> Result<Value, String> {
        let followed = self.harness.task(id).and_then(|task| task.followed.take());
        let Some(Followed { window_id, old_error, failure, .. }) = followed else {
            return Err("nothing was sent".into());
        };
        if let Some(window) = self.windows.get_mut(&window_id) {
            match &window.error {
                None => window.error = old_error,
                Some(error) => {
                    let error = error.clone();
                    let problem = format!("the window shows an error now: {error}");
                    if let Some(task) = self.harness.task(id) {
                        task.own_error = Some(error);
                    }
                    return Err(problem);
                }
            }
        }
        if let Some(failure) = failure {
            return Err(failure);
        }
        if let Some(private) = self.private_in(&window_id) {
            return Ok(json!({ "left_out": private_note(private) }));
        }
        let state = self.app(&window_id).map(|app| app.state_json());
        Ok(json!({ "state": state.map(|state| brief(&state)) }))
    }

    /// An app's command did not happen. If it followed from the agent's message, the agent will
    /// hear about it.
    pub(crate) fn tell_agent(&mut self, request: &Request, error: &OsError) {
        let mut all = self.harness.tasks.iter_mut().filter_map(|task| task.followed.as_mut());
        if let Some(followed) = all.find(|it| request.belongs_to(it.seq)) {
            followed.failure = Some(error.to_string());
        }
    }
}

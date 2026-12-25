//! The agent's messages to apps. A click may start a command that takes a while or that a person
//! has to allow, and only then the app has its answer. So the agent waits for everything that
//! follows from its message, and never looks at a window that is still empty.

use os_core::{Message, OsError};
use serde_json::{Value, json};

use super::brief;
use super::tools::Ran;
use crate::effects::Request;
use crate::runtime::Runtime;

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
    pub(super) fn send_message(&mut self, message: Message) -> Result<Ran, String> {
        if message.msg_type.starts_with("os.") {
            let opens = message.msg_type == "os.open";
            self.perform(message).map_err(|error| self.explain(error))?;
            let opened = self.windows.front().filter(|_| opens);
            let output = opened.map_or(json!("done"), |window| json!({ "opened": window.id }));
            return Ok(Ran::Now(output));
        }
        let seq = self.last_seq() + 1;
        let window = self.windows.get_mut(&message.window_id);
        self.harness.followed = Some(Followed {
            window_id: message.window_id.clone(),
            seq,
            old_error: window.and_then(|window| window.error.take()),
            failure: None,
        });
        match self.perform(message) {
            Ok(()) => Ok(Ran::Followed),
            Err(error) => {
                let followed = self.outcome();
                Err(followed.err().unwrap_or_else(|| self.explain(error)))
            }
        }
    }

    /// What came of the message that the agent follows: the app's new state, a new error, or a
    /// person's no. `None` while something that followed from it is still going on.
    pub(super) fn followed_result(&mut self) -> Option<Result<Value, String>> {
        let is_open = self.harness.followed.as_ref().is_some_and(|it| self.is_open(it.seq));
        (!is_open).then(|| self.outcome())
    }

    fn outcome(&mut self) -> Result<Value, String> {
        let Some(Followed { window_id, old_error, failure, .. }) = self.harness.followed.take()
        else {
            return Err("nothing was sent".into());
        };
        if let Some(window) = self.windows.get_mut(&window_id) {
            match &window.error {
                None => window.error = old_error,
                Some(error) => return Err(format!("the window shows an error now: {error}")),
            }
        }
        if let Some(failure) = failure {
            return Err(failure);
        }
        let state = self.app(&window_id).map(|app| app.state_json());
        Ok(json!({ "state": state.map(|state| brief(&state)) }))
    }

    /// An app's command did not happen. If it followed from the agent's message, the agent will
    /// hear about it.
    pub(crate) fn tell_agent(&mut self, request: &Request, error: &OsError) {
        let followed = self.harness.followed.as_mut().filter(|it| request.belongs_to(it.seq));
        if let Some(followed) = followed {
            followed.failure = Some(error.to_string());
        }
    }
}

//! The seven tools. Each error says what would have worked, because the next thing that reads it
//! is a model that tries again.

use os_core::agent::FsOp;
use os_core::{Command, Message, OsError, ToolCall};
use serde_json::{Value, json};

use super::{AGENT_CAPABILITIES, agent, brief};
use crate::desktop::DESKTOP_ID;
use crate::permissions::may_send;
use crate::runtime::Runtime;

/// How a tool call that didn't fail went.
pub(super) enum Ran {
    Now(Value),
    /// The result comes later, under this ticket: a program has to end or a person to answer.
    Later(u64),
}

impl Runtime {
    /// Runs one tool call for the task of `window_id`.
    pub(super) fn run_tool(&mut self, window_id: &str, call: &ToolCall) -> Result<Ran, String> {
        match call.clone() {
            ToolCall::InspectUi { window_id } => {
                let look = self.inspect(window_id.as_deref().unwrap_or(DESKTOP_ID));
                look.map(Ran::Now).map_err(|error| self.explain(error))
            }
            ToolCall::SendMessage { window_id, msg_type, payload } => {
                let message = self.message_from_agent(&window_id, &msg_type, payload)?;
                self.send_message(message).map(Ran::Now)
            }
            ToolCall::PatchWindow { window_id, lua, new_window } => {
                let patched = if new_window {
                    let opened = self.open_app_from_source(agent(), &window_id, &lua);
                    opened.map(|id| json!({ "opened": id }))
                } else {
                    self.patch_app(agent(), &window_id, &lua).map(|()| json!("patched"))
                };
                patched.map(Ran::Now).map_err(|error| self.explain(error))
            }
            ToolCall::FsOps { op, path, content } => {
                let command = match op {
                    FsOp::List => Command::ListDir { path },
                    FsOp::Read => Command::ReadFile { path },
                    FsOp::Write => Command::WriteFile { path, content },
                    FsOp::Delete => Command::DeletePath { path },
                };
                self.start_command(window_id, command)
            }
            ToolCall::RunCommand { command } => {
                self.start_command(window_id, Command::RunShell { command, ask_first: false })
            }
            ToolCall::ScheduleEvent { window_id, delay_ms, msg_type, payload } => {
                let message = self.message_from_agent(&window_id, &msg_type, payload)?;
                let Message { msg_type, payload, .. } = message;
                self.start_command(&window_id, Command::Schedule { delay_ms, msg_type, payload })
            }
            // The step itself says it to the person.
            ToolCall::Reply { text } if text.trim().is_empty() => Err("`text` is empty".into()),
            ToolCall::Reply { .. } => Ok(Ran::Now(json!("the person can read it"))),
        }
    }

    fn start_command(&mut self, window_id: &str, command: Command) -> Result<Ran, String> {
        let ticket = self.request(agent(), window_id, command, &AGENT_CAPABILITIES);
        ticket.map(Ran::Later).map_err(|error| error.to_string())
    }

    /// Checks a message before it is sent. An app ignores a message that it doesn't know, and
    /// then the agent would believe that something happened.
    fn message_from_agent(
        &self,
        window_id: &str,
        msg_type: &str,
        mut payload: Value,
    ) -> Result<Message, String> {
        if payload.is_null() {
            payload = json!({});
        }
        if !payload.is_object() {
            return Err(r#"`payload` must be an object, such as { "value": "text" }"#.into());
        }
        // A model that saw the button `remove:3` may well send `remove:3`.
        let msg_type = match msg_type.split_once(':') {
            Some((name, arg)) => {
                payload["arg"] = json!(arg);
                name
            }
            None => msg_type,
        };
        if msg_type.starts_with("os.") {
            if !may_send(&agent(), msg_type) {
                return Err(format!("only a person can send `{msg_type}`"));
            }
            return Ok(Message::new(agent(), window_id, msg_type, payload));
        }
        let Some(app) = self.app(window_id) else {
            return Err(self.explain(OsError::UnknownWindow(window_id.into())));
        };
        let known = app.available_messages();
        if !known.iter().any(|name| name == msg_type) {
            let known = known.join(", ");
            return Err(format!(
                "`{window_id}` has no message `{msg_type}`. Its messages are: {known}"
            ));
        }
        Ok(Message::new(agent(), window_id, msg_type, payload))
    }

    /// Sends a message and reports what came of it: the app's new state, a new error, a
    /// question to the person, or the id of a window that was opened.
    fn send_message(&mut self, message: Message) -> Result<Value, String> {
        let window_id = message.window_id.clone();
        if message.msg_type.starts_with("os.") {
            let opens = message.msg_type == "os.open";
            self.perform(message).map_err(|error| self.explain(error))?;
            let opened = self.windows.front().filter(|_| opens);
            return Ok(opened.map_or(json!("done"), |window| json!({ "opened": window.id })));
        }

        // Without the old error, a second one with the same text can be noticed.
        let old_error = self.windows.get_mut(&window_id).and_then(|window| window.error.take());
        let old_questions = self.questions.len();
        let result = self.perform(message);
        if let Some(window) = self.windows.get_mut(&window_id) {
            match &window.error {
                None => window.error = old_error,
                Some(error) => return Err(format!("the window shows an error now: {error}")),
            }
        }
        result.map_err(|error| self.explain(error))?;
        if self.questions.len() > old_questions {
            return Ok(json!("sent, but nothing is done until the person allows it"));
        }
        let state = self.app(&window_id).map(|app| app.state_json());
        Ok(json!({ "state": state.map(|state| brief(&state)) }))
    }

    /// The error in words, with the names that would have worked.
    fn explain(&self, error: OsError) -> String {
        let (names, kind): (Vec<String>, _) = match &error {
            OsError::UnknownWindow(_) => {
                (self.windows.iter().map(|window| window.id.clone()).collect(), "open windows")
            }
            OsError::UnknownApp(_) => {
                (self.registry.infos().into_iter().map(|app| app.id).collect(), "apps")
            }
            _ => return error.to_string(),
        };
        let names = if names.is_empty() { "(none)".into() } else { names.join(", ") };
        format!("{error}. The {kind} are: {names}")
    }
}

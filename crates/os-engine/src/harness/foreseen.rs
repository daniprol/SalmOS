//! What an app will write next when the agent goes on with the work of the person in it, so that they are asked once
//! and see how the file will be in the end.
//!
//! Each message makes an app save its file, and a question for each of twelve messages helps nobody. So the
//! messages that are left are tried in a copy of the app that can't do anything. The yes counts for exactly the
//! texts that came out there. When the app writes something else later, the person is asked again.

use os_core::{App, Command, Entry, Message, ToolCall};
use serde_json::Value;

use super::just_did::words;
use super::tools::with_arg;
use super::{CUT_END, agent};
use crate::desktop::Window;
use crate::effects::Request;
use crate::runtime::Runtime;

/// What becomes of an app when it gets some messages.
struct Tried {
    app: Box<dyn App>,
    commands: Vec<Command>,
}

impl Runtime {
    /// The files that the window of `request` writes because of the messages that the run still sends to it.
    pub(crate) fn foreseen_writes(&self, request: &Request) -> Vec<Request> {
        let is_of_app = request.ticket.is_none()
            && request.actor == agent()
            && matches!(request.command, Command::WriteFile { .. });
        let task = self.harness.tasks.iter().find(|it| Some(it.id.as_str()) == request.run());
        let Some(task) = task.filter(|it| is_of_app && it.prompt.goes_on.is_some()) else {
            return Vec::new();
        };
        let calls = task.calls.iter().map_while(|call| match call {
            ToolCall::SendMessage { msg_type, payload, .. } => Some((&**msg_type, payload)),
            _ => None,
        });
        let commands = self.tried(&request.window_id, calls).map(|it| it.commands);
        let writes = commands.into_iter().flatten();
        let writes = writes.filter(|it| matches!(it, Command::WriteFile { .. }));
        writes.map(|command| Request { command, ..request.clone() }).collect()
    }

    /// Whether the messages change something, and leave the rows alone that the person has just put there. A model
    /// easily counts wrong when each message moves the rows. True when nobody can know it before.
    pub(super) fn can_send(&self, window_id: &str, entries: &[Entry]) -> bool {
        let messages = entries.iter().map(|it| (&*it.msg_type, &it.payload));
        let Some(tried) = self.tried(window_id, messages) else { return true };
        let after = tried.app.snapshot().model;
        if self.app(window_id).is_some_and(|app| app.snapshot().model == after) {
            return false;
        }
        let mut left = Vec::new();
        rows_in(&after, &mut left);
        let did = self.just_did(window_id);
        let mut new = did.iter().filter(|it| it.at.ends_with(']') && !it.after.is_empty());
        new.all(|it| {
            it.after.ends_with(CUT_END)
                || it.after.lines().all(|row| left.iter().any(|it| it == row))
        })
    }

    /// Sends messages to a copy of the app. What it wants to do is not done.
    fn tried<'a>(
        &self,
        window_id: &str,
        messages: impl Iterator<Item = (&'a str, &'a Value)>,
    ) -> Option<Tried> {
        let mut app = self.copy_of_app(self.windows.get(window_id)?)?;
        let mut commands = Vec::new();
        for (msg_type, payload) in messages {
            let (msg_type, payload) = with_arg(msg_type, payload.clone()).ok()?;
            commands.extend(app.update(Message::new(agent(), window_id, msg_type, payload)));
            if app.crash().is_some() {
                return None;
            }
        }
        Some(Tried { app, commands })
    }

    /// The app of a window with what is in it now. `None` for an app whose model nobody can copy.
    fn copy_of_app(&self, window: &Window) -> Option<Box<dyn App>> {
        let state = window.app.snapshot();
        state.model.as_object().filter(|model| !model.is_empty())?;
        let copy = match &window.source {
            Some(source) => (self.from_source)(&window.id, source),
            None => self.registry.open(&window.app_id),
        };
        let mut copy = copy.ok()?;
        copy.restore(&state).ok()?;
        Some(copy)
    }
}

/// Every entry of every list, in the words of [`JustDid`](os_core::JustDid).
fn rows_in(value: &Value, rows: &mut Vec<String>) {
    match value {
        Value::Array(all) => all.iter().for_each(|row| {
            rows.extend(words(row).lines().map(String::from));
            rows_in(row, rows);
        }),
        Value::Object(fields) => fields.values().for_each(|field| rows_in(field, rows)),
        _ => {}
    }
}

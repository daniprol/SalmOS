//! What the agent harness needs besides [`Runtime::dispatch`]: run commands and wait for their
//! results, collect prompts, and change or create apps.

use os_core::{Actor, Capability, Change, ChangeKind, Command, Message, OsError, ToolResult};
use serde_json::json;

use super::Runtime;
use crate::desktop::check_view;
use crate::effects::Request;
use crate::history::Step;

/// A prompt for the AI agent. See [`Runtime::take_prompts`].
#[derive(Debug, Clone, PartialEq)]
pub struct AgentPrompt {
    pub window_id: String,
    pub prompt: String,
    /// The widget that the person pointed at.
    pub target: Option<String>,
}

impl Runtime {
    /// Runs a command for an agent's tool, through the same gate as every app. Returns a ticket:
    /// the result is in [`Runtime::take_results`] under that number, at once for most commands,
    /// and after minutes when a person has to agree first.
    ///
    /// `window_id` is the window that the agent works for: `Schedule` and `Send` go there.
    pub fn request(
        &mut self,
        actor: Actor,
        window_id: &str,
        command: Command,
        capabilities: &[Capability],
    ) -> Result<u64, OsError> {
        let details = serde_json::to_value(&command)?;
        let event = self.log(Message::new(actor.clone(), window_id, "os.request", details))?;
        let ticket = self.next_id();
        let request = Request {
            actor,
            window_id: window_id.into(),
            command,
            code_was_patched: false,
            step: Some(Step::new(&event, false)),
            ticket: Some(ticket),
        };
        self.submit(request, capabilities);
        self.settle()?;
        Ok(ticket)
    }

    /// The results of [`Runtime::request`] that arrived since the last call.
    pub fn take_results(&mut self) -> Vec<(u64, ToolResult)> {
        self.results.drain(..).collect()
    }

    /// What people and apps asked the agent since the last call.
    pub fn take_prompts(&mut self) -> Vec<AgentPrompt> {
        self.prompts.drain(..).collect()
    }

    /// Changes a running app with Lua code. The app stays as it was when the code fails or its
    /// new view is not allowed. This can be undone.
    pub fn patch_app(&mut self, actor: Actor, window_id: &str, lua: &str) -> Result<(), OsError> {
        let window = self
            .windows
            .get_mut(window_id)
            .ok_or_else(|| OsError::UnknownWindow(window_id.into()))?;
        let before = window.app.snapshot();
        window.app.apply_lua_patch(lua)?;
        if let Err(error) = check_view(&window.app.view(), &window.app.capabilities()) {
            window.app.restore(&before)?;
            return Err(error);
        }
        let after = window.app.snapshot();
        let label = format!("{actor}: patch");
        let event = self.log(Message::new(actor, window_id, "os.patch", json!({ "lua": lua })))?;
        let change = Change {
            seq: event.seq,
            at_ms: event.at_ms,
            window_id: window_id.into(),
            label,
            kind: ChangeKind::App { before, after },
        };
        self.history.push(self.store.as_mut(), change)?;
        self.settle()
    }

    /// Opens a new window with an app that an agent wrote. Returns the window's id: `id`, or
    /// `id-2` when that is taken.
    pub fn open_app_from_source(
        &mut self,
        actor: Actor,
        id: &str,
        source: &str,
    ) -> Result<String, OsError> {
        if id.trim().is_empty() {
            return Err(OsError::Invalid("the new app needs an id".into()));
        }
        let app = (self.from_source)(id, source)?;
        check_view(&app.view(), &app.capabilities())?;
        self.log(Message::new(actor, id, "os.open_source", json!({ "source": source })))?;
        let window_id = self.open_window(id, app, Some(source.into()));
        self.settle()?;
        Ok(window_id)
    }
}

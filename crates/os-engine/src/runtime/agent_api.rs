//! What the agent harness needs besides [`Runtime::dispatch`]: run commands and wait for their
//! results, and change or create apps.

use os_core::{Capability, ChangeKind, Command, Message, OsError, ToolResult, tr};
use serde_json::json;

use super::Runtime;
use crate::desktop::{BAR_ID, check_bar, check_view};
use crate::drawer::slug;
use crate::effects::{Request, command_name};
use crate::history::{Author, Step, patch_label};

/// How many letters the id of a window has, at most.
const MAX_ID: usize = 24;

impl Runtime {
    /// Runs a command for an agent's tool, through the same gate as every app. Returns a ticket:
    /// the result is in [`Runtime::take_results`] under that number, at once for most commands,
    /// and after minutes when a person has to agree first.
    ///
    /// `window_id` is the window that the agent works for: `Schedule` and `Send` go there.
    pub fn request(
        &mut self,
        by: impl Into<Author>,
        window_id: &str,
        command: Command,
        capabilities: &[Capability],
    ) -> Result<u64, OsError> {
        let Author { actor, run } = by.into();
        let details = if command.is_private() {
            json!({ "cmd": command_name(&command) })
        } else {
            let kept = self.command_without_words(&actor, window_id, &command);
            serde_json::to_value(kept.as_ref().unwrap_or(&command))?
        };
        let event = self.log(Message::new(actor.clone(), window_id, "os.request", details))?;
        let ticket = self.next_id();
        let request = Request {
            actor,
            window_id: window_id.into(),
            command,
            code_was_patched: false,
            step: Some(Step { run, ..Step::new(&event, tr("The agent"), false) }),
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

    /// The result with this ticket, if it is there.
    pub(crate) fn take_result(&mut self, ticket: u64) -> Option<ToolResult> {
        let index = self.results.iter().position(|(known, _)| *known == ticket)?;
        self.results.remove(index).map(|(_, result)| result)
    }

    /// Changes a running app, or the taskbar, with Lua code. The app stays as it was when the
    /// code fails or its new view is not allowed. This can be undone.
    pub fn patch_app(
        &mut self,
        by: impl Into<Author>,
        window_id: &str,
        lua: &str,
    ) -> Result<(), OsError> {
        let by = by.into();
        self.refuse_trial(window_id)?;
        self.check_moment(&by.actor)?;
        self.follow_main(window_id);
        // Other code makes another view, and what is new in it has outlines, see `outline_change`.
        self.mark_window_work(window_id);
        let app = self.app_mut(window_id)?;
        let (mut before, old_view) = (app.snapshot(), app.view());
        app.apply_lua_patch(lua)?;
        let view = app.view();
        let mut checked = check_view(&view, window_id, &app.capabilities(), true)
            .and_then(|()| self.check_apps_of_parts(&view));
        if window_id == BAR_ID {
            checked = checked.and_then(|()| check_bar(&view));
        }
        let app = self.app_mut(window_id)?;
        if let Err(error) = checked {
            app.restore(&before)?;
            return Err(error);
        }
        let mut after = app.snapshot();
        if !app.undoes_model() {
            (before.model, after.model) = (json!({}), json!({}));
        }
        let label = patch_label(app.title());
        self.windows.grow(window_id);
        self.forget_ideas(window_id);
        let patch = json!({ "lua": lua });
        let event = self.log(Message::new(by.actor.clone(), window_id, "os.patch", patch))?;
        self.record(event.seq, &by, window_id, label, ChangeKind::App { before, after })?;
        self.mark_code(&by, window_id);
        self.outline_change(window_id, &old_view);
        // New code can need a file that the app never read, and would wait for it until some file changes.
        self.tell_about_files(window_id);
        self.settle()
    }

    /// Opens a new window with an app that an agent wrote. Returns the window's id: `id`, or
    /// `id-2` when that is taken.
    pub fn open_app_from_source(
        &mut self,
        by: impl Into<Author>,
        id: &str,
        source: &str,
    ) -> Result<String, OsError> {
        let by = by.into();
        self.check_moment(&by.actor)?;
        if id.trim().is_empty() {
            return Err(OsError::Invalid("the new app needs an id".into()));
        }
        // Whoever looks at the desktop reads the ids of all windows, so there is no room for a sentence.
        let id = &slug(id, MAX_ID);
        let app = (self.from_source)(id, source)?;
        let view = app.view();
        check_view(&view, id, &app.capabilities(), true)?;
        self.check_apps_of_parts(&view)?;
        let event = self.log(Message::new(
            by.actor.clone(),
            id,
            "os.open_source",
            json!({ "source": source }),
        ))?;
        let window_id = self.open_window(id, app, Some(source.into()));
        self.windows.find_mut(&window_id)?.place.minimized = self.works_alone(&by);
        self.record_opened(event.seq, &by, &window_id)?;
        self.mark_code(&by, &window_id);
        self.settle()?;
        Ok(window_id)
    }
}

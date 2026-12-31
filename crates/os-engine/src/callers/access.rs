//! What a caller may use: the tools here, and of the windows that the person chose those whose app can't reach further
//! than its own window.

use os_core::{Capability, Command, Message, OsError, Scope, ToolCall, tr};
use serde_json::{Value, json};

use super::{Access, OVER, caller_of};
use crate::desktop::DESKTOP_ID;
use crate::harness::{Ran, agent, name_of};
use crate::runtime::Runtime;

/// An app with any other capability could use other windows, the web or a shell for the caller, or shows letters.
const HARMLESS: [Capability; 4] =
    [Capability::FsRead, Capability::FsWrite, Capability::FsDelete, Capability::AskAgent];
const LOOK: &str = "Use `inspect_ui` without `window_id` to see your windows";

impl Runtime {
    /// The caller that a run is for.
    fn caller_of_run(&self, run: &str) -> Option<&super::Calling> {
        let id = caller_of(&self.harness.run(run)?.conversation)?;
        self.callers.all.iter().find(|caller| caller.id == id)
    }

    /// Checks a call of a caller, and carries out those that work in another way for it. `None` when the usual tool does it.
    pub(crate) fn run_caller_tool(
        &mut self,
        run: &str,
        call: &ToolCall,
    ) -> Result<Option<Ran>, String> {
        if let ToolCall::LetIn { name } = call {
            let command = self.question_of_caller(run, name).ok_or(OVER)?;
            return self.start_command(run, DESKTOP_ID, command).map(Some);
        }
        let Some(Access::Has(scope)) = self.caller_of_run(run).map(|it| it.access.clone()) else {
            return Err(OVER.into());
        };
        match call {
            ToolCall::InspectUi { window_id, .. }
                if window_id.as_deref().is_none_or(|id| id == DESKTOP_ID) =>
            {
                Ok(Some(Ran::Now(self.windows_for(&scope))))
            }
            ToolCall::SendMessage { msg_type, payload, .. } if name_of(msg_type) == "os.open" => {
                self.open_for_caller(run, &scope, msg_type, payload).map(|it| Some(Ran::Now(it)))
            }
            ToolCall::SendMessage { msg_type, .. } if msg_type.starts_with("os.") => {
                Err(format!("an agent outside of SalmOS can't send `{}`", name_of(msg_type)))
            }
            ToolCall::PatchWindow { new_window: true, .. } => {
                Err("an agent outside of SalmOS can only change the apps that are open".into())
            }
            ToolCall::HandOver { from, to, .. } => {
                self.check_window(&scope, from).and_then(|()| self.check_window(&scope, to))?;
                Ok(None)
            }
            ToolCall::InspectUi { .. }
            | ToolCall::SendMessage { .. }
            | ToolCall::PatchWindow { .. } => {
                self.check_window(&scope, window_of(call).unwrap_or_default())?;
                Ok(None)
            }
            ToolCall::Reply { .. } => Ok(None),
            _ => Err("an agent outside of SalmOS has no such tool".into()),
        }
    }

    fn check_window(&self, scope: &Scope, id: &str) -> Result<(), String> {
        if !scope.has_window(id, &self.spaces) || self.windows.get(id).is_none() {
            return Err(format!("you have no window `{id}`. {LOOK}"));
        }
        if !self.is_for_callers(id) {
            return Err(format!("only the person can use `{id}`. {LOOK}"));
        }
        Ok(())
    }

    /// Whether a window can be given to a caller at all.
    fn is_for_callers(&self, id: &str) -> bool {
        self.windows.get(id).is_some_and(|window| {
            window.app.capabilities().iter().all(|it| HARMLESS.contains(it))
                && self.why_not_shared(window).is_none()
                && !self.is_closed_to_models(id)
        })
    }

    /// The windows of a caller, instead of the whole desktop with all that is around them.
    fn windows_for(&mut self, scope: &Scope) -> Value {
        self.observe();
        let front = self.windows.front().map(|window| window.id.clone());
        let mine = self.windows.iter().filter(|window| {
            scope.has_window(&window.id, &self.spaces) && self.is_for_callers(&window.id)
        });
        let windows = mine.map(|window| {
            json!({
                "id": window.id,
                "title": window.title(),
                "app": window.app_id,
                "focused": front.as_ref() == Some(&window.id),
            })
        });
        let mut all = json!({ "windows": windows.collect::<Vec<_>>() });
        if *scope == Scope::Desktop {
            all["apps"] = json!(self.app_ids());
            all["note"] = json!(
                "`inspect_ui` with an id shows what is in a window. To open one of `apps`, send `os.open` with \
                 { \"app\": id } to the window `desktop`"
            );
        }
        all
    }

    /// Opens an app without a first message for it, because that could be for an app that is not for callers.
    fn open_for_caller(
        &mut self,
        run: &str,
        scope: &Scope,
        msg_type: &str,
        payload: &Value,
    ) -> Result<Value, String> {
        if *scope != Scope::Desktop {
            return Err("the person gave you only some windows, so you can't open others".into());
        }
        let app = msg_type.split_once(':').map(|(_, app)| app).or(payload["app"].as_str());
        let app = app.ok_or("the message needs `app`")?.to_string();
        let message = Message::new(agent(), DESKTOP_ID, "os.open", json!({ "app": app }));
        self.perform(message, Some(run.into())).map_err(|error| self.explain(error))?;
        let opened = self.windows.front().map(|window| window.id.clone()).unwrap_or_default();
        let is_mine = self.is_for_callers(&opened);
        let note =
            if is_mine { "look at it with `inspect_ui`" } else { "only the person can use it" };
        Ok(json!({ "opened": opened, "note": note }))
    }

    /// What the person is asked for the first call: the window that it is about, or the one in front.
    fn question_of_caller(&self, run: &str, name: &str) -> Option<Command> {
        let caller = self.caller_of_run(run).filter(|it| it.access == Access::Asked)?;
        let named = caller.calls.front().and_then(|(call, _)| window_of(call));
        let named = named.filter(|id| self.is_for_callers(id)).map(String::from);
        let front = || {
            let windows = self.windows.iter().filter(|it| it.is_on(None));
            let mine = windows.filter(|it| self.is_for_callers(&it.id));
            mine.last().map(|window| window.id.clone())
        };
        Some(Command::LetIn {
            caller: caller.id.clone(),
            name: name.into(),
            window: named.or_else(front),
            space: self.in_space.clone(),
            all: false,
        })
    }

    /// The person said yes to [`Command::LetIn`].
    pub(crate) fn let_in(&mut self, id: &str, scope: Scope) -> Result<Value, OsError> {
        if let Scope::Window { id } = &scope {
            self.windows.find_mut(id)?;
        }
        let caller = self.callers.with_id(id);
        let caller = caller.filter(|caller| caller.access == Access::Asked);
        let caller =
            caller.ok_or_else(|| OsError::Denied(tr("it is not there any more").into()))?;
        caller.access = Access::Has(scope.clone());
        self.version += 1;
        if let Scope::Window { id: window } = scope {
            self.move_visit(id, &window);
        }
        Ok(json!("you are in"))
    }
}

/// The window that a call is about.
fn window_of(call: &ToolCall) -> Option<&str> {
    match call {
        ToolCall::InspectUi { window_id, .. } => window_id.as_deref(),
        ToolCall::SendMessage { window_id, .. } | ToolCall::PatchWindow { window_id, .. } => {
            Some(window_id)
        }
        ToolCall::HandOver { to, .. } => Some(to),
        _ => None,
    }
}

/// What a yes gives. Without a window there is only the wide answer.
pub(crate) fn scope_of(window: Option<String>, space: Option<String>, all: bool) -> Scope {
    match (window, space) {
        (Some(window), _) if !all => Scope::window(window),
        (_, Some(space)) => Scope::Space { id: space },
        _ => Scope::Desktop,
    }
}

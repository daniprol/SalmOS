//! The wall around each app: a mistake in its code never ends the desktop.
//!
//! An app is Rust code, or Lua and WebAssembly run by Rust code, and any of it can panic. [`Walled`] passes everything on
//! to the app and catches that. An `update` that crashed never happened: the runtime sees [`App::crash`] and puts a new
//! copy of the app into the state from before. When the app can't even show itself, its window says so, and undo or a new
//! window helps.
//!
//! What no wall can catch ends the whole program: no memory left, or a stack that overflows. So whoever reads
//! files of strangers does it in a program of its own, like the pictures of the Viewer.

use std::any::Any;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use os_core::{
    App, AppState, Capability, Command, Computer, IconName, Message, MessageFields, OsError,
    PartNames, SystemInfo, TextStyle, UiNode, tr, tr_with,
};
use serde_json::Value;

/// Starts a new copy of the app.
type Make = Rc<dyn Fn() -> Result<Box<dyn App>, OsError>>;

pub struct Walled {
    app: Box<dyn App>,
    make: Make,
    /// Why it crashed. It stays until the app has a new state.
    crash: RefCell<Option<String>>,
}

/// Starts an app behind its wall.
pub fn walled(make: Make) -> Result<Box<dyn App>, OsError> {
    let app = start(&make)?;
    Ok(Box::new(Walled { app, make, crash: RefCell::default() }))
}

fn start(make: &Make) -> Result<Box<dyn App>, OsError> {
    guard(|| make()).unwrap_or_else(|reason| Err(OsError::Invalid(crashed(&reason))))
}

/// Runs code that may panic. The error is what it said.
pub fn guard<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|panic| words_of(panic.as_ref()))
}

fn words_of(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    let text = text.or_else(|| panic.downcast_ref::<&str>().copied());
    text.unwrap_or(tr("nobody knows why")).into()
}

pub fn crashed(reason: &str) -> String {
    tr_with("it crashed: {reason}", &[("reason", &reason)])
}

impl Walled {
    /// Asks the app something. When it crashes, the answer is the usual one.
    fn ask<T: Default>(&self, question: impl FnOnce(&dyn App) -> T) -> T {
        guard(|| question(self.app.as_ref())).unwrap_or_else(|reason| {
            self.crash.replace(Some(reason));
            T::default()
        })
    }

    fn show(&self, view: impl FnOnce(&dyn App) -> UiNode) -> UiNode {
        if self.crash.borrow().is_none()
            && let Some(node) = self.ask(|app| Some(view(app)))
        {
            return node;
        }
        let reason = self.crash.borrow().clone().unwrap_or_default();
        let help =
            tr("Undo takes back the last step. Or close this window and open the app again. \
                       Everything else on the desktop goes on.");
        let children = vec![
            UiNode::text(
                tr_with("This app made a mistake: {reason}", &[("reason", &reason)]),
                TextStyle::Error,
            ),
            UiNode::text(help, TextStyle::Normal),
        ];
        UiNode::window(self.app.title(), children)
    }
}

impl App for Walled {
    fn id(&self) -> &str {
        self.app.id()
    }

    fn title(&self) -> &str {
        self.app.title()
    }

    fn icon(&self) -> IconName {
        self.app.icon()
    }

    fn crash(&self) -> Option<String> {
        self.crash.borrow().clone()
    }

    fn code(&self) -> Option<&str> {
        self.app.code()
    }

    fn state_json(&self) -> Value {
        self.ask(|app| app.state_json())
    }

    fn available_messages(&self) -> Vec<String> {
        self.ask(|app| app.available_messages())
    }

    fn message_fields(&self) -> MessageFields {
        self.ask(|app| app.message_fields())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        let result = guard(|| self.app.update(msg));
        self.crash = RefCell::new(result.as_ref().err().cloned());
        result.unwrap_or_default()
    }

    fn view(&self) -> UiNode {
        self.show(|app| app.view())
    }

    fn view_for_agent(&self) -> UiNode {
        self.show(|app| app.view_for_agent())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        let result = guard(|| self.app.apply_lua_patch(lua_code));
        result.unwrap_or_else(|reason| Err(OsError::Invalid(crashed(&reason))))
    }

    /// Without a net: an empty answer would take the place of what the person has in the app.
    fn snapshot(&self) -> AppState {
        self.app.snapshot()
    }

    /// After a crash, nobody knows what is left of the app, so a new copy gets the state.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        let mut state = state.clone();
        if self.crash.take().is_some() {
            if state.model.as_object().is_none_or(|fields| fields.is_empty()) {
                // A system app, whose model is not in the history.
                state.model = guard(|| self.app.keeps()).unwrap_or_default();
            }
            self.app = start(&self.make)?;
        }
        let result = guard(|| self.app.restore(&state));
        result.unwrap_or_else(|reason| Err(OsError::Invalid(crashed(&reason))))
    }

    fn capabilities(&self) -> Vec<Capability> {
        self.ask(|app| app.capabilities())
    }

    fn services(&self) -> Vec<String> {
        self.ask(|app| app.services())
    }

    /// Without a net, because no folders means all of them.
    fn folders(&self) -> Vec<String> {
        self.app.folders()
    }

    fn sites(&self) -> Vec<String> {
        self.ask(|app| app.sites())
    }

    fn remembers(&self) -> Vec<String> {
        self.ask(|app| app.remembers())
    }

    fn views(&self) -> Option<Vec<String>> {
        self.ask(|app| app.views())
    }

    fn card(&self) -> Option<UiNode> {
        self.ask(|app| app.card())
    }

    fn tells(&self) -> MessageFields {
        self.ask(|app| app.tells())
    }

    fn parts(&self) -> PartNames {
        self.ask(|app| app.parts())
    }

    fn view_as(&mut self, name: &str) -> Result<(), OsError> {
        let result = guard(|| self.app.view_as(name));
        result.unwrap_or_else(|reason| Err(OsError::Invalid(crashed(&reason))))
    }

    fn undoes_model(&self) -> bool {
        self.app.undoes_model()
    }

    /// Without a net, because the usual answer is no.
    fn is_private(&self) -> bool {
        self.app.is_private()
    }

    fn keeps(&self) -> Value {
        guard(|| self.app.keeps()).unwrap_or_else(|_| self.app.snapshot().model)
    }

    fn is_saving(&self) -> bool {
        self.ask(|app| app.is_saving())
    }

    fn news(&self) -> usize {
        self.ask(|app| app.news())
    }

    fn computer(&self) -> Option<Computer> {
        self.ask(|app| app.computer())
    }

    fn observe(&mut self, system: &SystemInfo) {
        if let Err(reason) = guard(|| self.app.observe(system)) {
            self.crash.replace(Some(reason));
        }
    }
}

#[cfg(test)]
mod tests;

//! The app that is tested: Lua, or a WebAssembly program. The rest of the checks makes no difference between them.

use os_core::{App, AppState, Command, Message, OsError, UiNode};

use super::stage::{Clock, set_clock};
use crate::lua::LuaApp;
use crate::lua::app::load_with_view;
use crate::wasm::{WasmApp, look};

/// What there is to test.
#[derive(Clone)]
pub enum Code {
    Lua(String),
    /// An app that runs already, with its model and its patches, and maybe one more patch.
    Changed {
        source: String,
        state: AppState,
        patch: Option<String>,
    },
    Program(Vec<u8>),
}

pub enum Tested {
    Lua(Box<LuaApp>),
    Program(Box<WasmApp>),
}

impl Code {
    /// Starts the app with this clock, and shows its first view.
    pub fn load(&self, id: &str, clock: &Clock) -> Result<(Tested, UiNode), OsError> {
        match self {
            Code::Lua(source) => {
                let (app, view) = load_with_view(id, source)?;
                set_clock(app.sandbox(), clock)?;
                Ok((Tested::Lua(Box::new(app)), view))
            }
            Code::Changed { source, state, patch } => {
                let (mut app, _) = load_with_view(id, source)?;
                app.restore(state)?;
                if let Some(patch) = patch {
                    app.apply_lua_patch(patch)?;
                }
                set_clock(app.sandbox(), clock)?;
                let view = app.try_view()?;
                Ok((Tested::Lua(Box::new(app)), view))
            }
            Code::Program(bytes) => {
                let mut app = look(id, bytes)?;
                app.follow(clock.clone());
                let view = app.try_view()?;
                Ok((Tested::Program(Box::new(app)), view))
            }
        }
    }
}

impl Tested {
    pub fn app(&self) -> &dyn App {
        match self {
            Tested::Lua(app) => app.as_ref(),
            Tested::Program(app) => app.as_ref(),
        }
    }

    pub fn app_mut(&mut self) -> &mut dyn App {
        match self {
            Tested::Lua(app) => app.as_mut(),
            Tested::Program(app) => app.as_mut(),
        }
    }

    /// Like `update`, but a mistake is an error and not a command that shows it.
    pub fn try_update(&mut self, message: &Message) -> Result<Vec<Command>, OsError> {
        match self {
            Tested::Lua(app) => app.try_update(message),
            Tested::Program(app) => app.try_update(message.clone()),
        }
    }

    pub fn try_view(&self) -> Result<UiNode, OsError> {
        match self {
            Tested::Lua(app) => app.try_view(),
            Tested::Program(app) => app.try_view(),
        }
    }

    /// The messages that it understands but no widget sends.
    pub fn listed_messages(&self) -> Vec<String> {
        match self {
            Tested::Lua(app) => app.listed_messages(),
            Tested::Program(app) => app.listed_messages(),
        }
    }
}

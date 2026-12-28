//! Terminal: runs shell commands in the workspace. A program that wants more than to write lines gets
//! the person's keys, see `os.type`.
//!
//! - [`session`]: the messages, and the lines on the screen. Start reading here.
//! - [`run`]: what an entered line does.
//! - [`pipe`]: `| ?` to the agent and `| :` to Lua.
//! - [`line`]: the line that is being typed, and the earlier commands.
//! - [`folder`]: `cd` and the prompt.

mod folder;
mod line;
mod pipe;
mod run;
mod session;

use os_core::{
    App, AppState, Capability, Command, Message, OsError, SystemInfo, UiNode, WindowInfo, tr,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{TERMINAL_ID, patches_only};
use crate::lua::LuaHooks;
use session::Session;

#[derive(Default)]
pub struct Terminal {
    session: Session,
    hooks: LuaHooks,
    /// For `os.windows()` in a line of Lua.
    windows: Vec<WindowInfo>,
}

impl App for Terminal {
    fn id(&self) -> &str {
        TERMINAL_ID
    }

    fn title(&self) -> &str {
        tr("Terminal")
    }

    fn state_json(&self) -> Value {
        json!(self.session)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["line", "run", "agent_done"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        self.session.update(&msg, &self.windows)
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.session.view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.session.view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    /// A new start brings back everything but the command that was running. Undo gives an empty
    /// model, which is not one of ours.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Ok(session) = Session::deserialize(&state.model) {
            self.session = session;
            self.session.running = None;
        }
        self.hooks.restore(&state.patches)
    }

    /// `FsRead` is for `cd`. `Desktop` is for stopping a command, for removing the error of an
    /// earlier one, and for a window with the result of Lua. `AskAgent` is for `| ?`.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Shell, Capability::FsRead, Capability::Desktop, Capability::AskAgent]
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.windows = system.windows.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_of_an_earlier_version_still_opens() {
        let old = json!({
            "folder": "docs", "draft": "ls", "draft_is_own": true, "running": null,
            "lines": [{ "text": "docs $ pwd", "is_error": false }], "recent": ["pwd"]
        });
        let mut terminal = Terminal::default();
        terminal.restore(&AppState { model: old, patches: Vec::new() }).unwrap();
        let model = terminal.state_json();
        assert_eq!((&model["folder"], &model["draft"]), (&json!("docs"), &json!("ls")));
        assert_eq!(model["lines"][0]["text"], "docs $ pwd");
    }
}

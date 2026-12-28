//! Browser: shows web pages with the widgets of SalmOS. The browser behind [`Command::Browse`]
//! loads a page and says what is on it, and the view turns that into widgets.
//!
//! What somebody writes in a form stays in this window until they press a button of the page. Then
//! all of it goes to the website at once. So when somebody else than the person does it, one
//! question covers everything that leaves this computer.

mod address;
mod markdown;
mod model;
mod on_page;
mod tabs;
#[cfg(test)]
mod tests;
mod view;

use os_core::{App, AppState, Capability, Command, Message, OsError, SystemInfo, UiNode, tr};
use serde_json::{Value, json};

use super::{BROWSER_ID, patches_only};
use crate::lua::LuaHooks;
pub(crate) use address::from_text;
pub(crate) use markdown::markdown;
use model::{Model, Trouble};

/// The messages that somebody can send. The ones about the page have the number of a thing on it
/// after a colon, as in `link:12`.
const MESSAGES: [&str; 24] = [
    "address",
    "go",
    "tab",
    "new_tab",
    "close_tab",
    "star",
    "bookmark",
    "back",
    "forward",
    "reload",
    "view",
    "outside",
    "section",
    "link",
    "row",
    "menu",
    "field",
    "check",
    "choice",
    "press",
    "apply",
    "input",
    "tool",
    "install",
];

#[derive(Default)]
pub struct Browser {
    model: Model,
    hooks: LuaHooks,
}

impl App for Browser {
    fn id(&self) -> &str {
        BROWSER_ID
    }

    fn title(&self) -> &str {
        tr("Browser")
    }

    /// With the page as a text, because that says the same in fewer words.
    fn state_json(&self) -> Value {
        let mut state = json!(self.model);
        if let (Some(page), Some(fields)) = (&self.model.page, state["page"].as_object_mut()) {
            fields.retain(|name, _| !["parts", "tools"].contains(&name.as_str()));
            fields.insert("text".into(), json!(markdown(page, &self.model.drafts)));
        }
        state
    }

    /// A page can be private. The next start only needs its address.
    fn keeps(&self) -> Value {
        let mut model = json!(self.model);
        if let Some(fields) = model.as_object_mut() {
            fields.retain(|name, _| name.starts_with("address"));
        }
        model
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&MESSAGES, &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        self.model.update(&msg)
    }

    fn view(&self) -> UiNode {
        // A picture can be a new one many times a second, so nothing else is made without need.
        if self.hooks.patches().is_empty() {
            return self.model.view(true);
        }
        self.hooks.view(&self.state_json(), self.model.view(false))
    }

    /// The page itself is in the state already.
    fn view_for_agent(&self) -> UiNode {
        if self.hooks.patches().is_empty() { self.model.window(None, false) } else { self.view() }
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        // An agent changes widgets. The person can't use the picture then, because it could lie.
        let before = std::mem::replace(&mut self.model.as_widgets, true);
        let result = self.hooks.apply(lua_code, &self.state_json(), &self.model.view(false));
        self.model.as_widgets = before || result.is_ok();
        result
    }

    fn observe(&mut self, system: &SystemInfo) {
        self.model.bookmarks.clone_from(&system.settings.bookmarks);
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    /// The page is gone after a new start. The address stays, so that one press on Go brings it
    /// back. Undo gives an empty model, which has no address.
    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        if let Some(address) = state.model["address"].as_str() {
            let address_is_own = state.model["address_is_own"] == true;
            self.model = Model { address: address.into(), address_is_own, ..Model::default() };
        }
        self.model.as_widgets |= !state.patches.is_empty();
        self.hooks.restore(&state.patches)
    }

    /// `Desktop` is for removing the error of an earlier page, and for the terminal.
    fn capabilities(&self) -> Vec<Capability> {
        vec![Capability::Web, Capability::Desktop]
    }
}

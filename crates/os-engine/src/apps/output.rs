//! Output: a window that a line of Lua in the terminal made, such as `cat a.json | : ui.table()`.
//! It only shows things. The OS treats its widgets like those of an app without any capability.

use os_core::{App, AppState, Command, IconName, Message, OsError, UiNode, tr};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::widgets::{dim, page};
use super::{OUTPUT_ID, patches_only};
use crate::lua::LuaHooks;

/// Many more widgets than anybody can look at would only make the OS slow.
const MAX_WIDGETS: usize = 2000;

#[derive(Default)]
pub struct Output {
    model: Model,
    hooks: LuaHooks,
}

#[derive(Default, Serialize, Deserialize)]
struct Model {
    view: Option<UiNode>,
}

impl App for Output {
    fn id(&self) -> &str {
        OUTPUT_ID
    }

    fn title(&self) -> &str {
        match &self.model.view {
            Some(UiNode::Window { title, .. }) => title,
            _ => tr("Output"),
        }
    }

    fn icon(&self) -> IconName {
        IconName::Terminal
    }

    fn state_json(&self) -> Value {
        json!(self.model)
    }

    fn available_messages(&self) -> Vec<String> {
        self.hooks.messages(&["show"], &self.view())
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        if msg.msg_type == "show" {
            match UiNode::deserialize(&msg.payload["view"]) {
                Ok(view) if count(&view) <= MAX_WIDGETS => self.model.view = Some(view),
                Ok(_) => return vec![Command::ReportError { error: "too many widgets".into() }],
                Err(error) => return vec![Command::ReportError { error: error.to_string() }],
            }
        } else if let Some(index) = msg.index("index")
            && let Some(view) = &mut self.model.view
        {
            select_row(view, &msg.msg_type, index);
        }
        Vec::new()
    }

    fn view(&self) -> UiNode {
        self.hooks.view(&self.state_json(), self.default_view())
    }

    fn apply_lua_patch(&mut self, lua_code: &str) -> Result<(), OsError> {
        self.hooks.apply(lua_code, &self.state_json(), &self.default_view())
    }

    fn snapshot(&self) -> AppState {
        patches_only(&self.hooks)
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)?;
        if let Ok(model) = Model::deserialize(&state.model)
            && model.view.is_some()
        {
            self.model = model;
        }
        Ok(())
    }
}

impl Output {
    fn default_view(&self) -> UiNode {
        let empty = || page(tr("Output"), 480, 320, vec![dim(tr("Nothing to show."))]);
        self.model.view.clone().unwrap_or_else(empty)
    }
}

fn count(view: &UiNode) -> usize {
    1 + view.children().into_iter().map(count).sum::<usize>()
}

/// Marks the row that was clicked, as everybody expects of a table.
fn select_row(view: &mut UiNode, name: &str, index: usize) {
    let UiNode::Window { children, .. } = view else { return };
    for child in children {
        if let UiNode::Table { id, selected_index, .. } | UiNode::List { id, selected_index, .. } =
            child
            && id == name
        {
            *selected_index = Some(index);
        }
    }
}

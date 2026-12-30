//! The app in a window from another computer. It has no model: the host does.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use os_core::{Actor, App, AppState, Command, IconName, Message, OsError, TextStyle, UiNode, tr};
use serde_json::{Value, json};

use super::{JOINED, harmless};
use crate::apps::OPEN_CARD;
use crate::apps::widgets::{dim, text, window};
use crate::lua::LuaHooks;
use crate::lua::app::collect_messages;

/// What the window shows, and what the person did in it. The connection fills the one and empties the other.
#[derive(Default)]
pub struct Shown {
    /// The id of the window over there.
    pub window: String,
    /// `None` until something arrived.
    pub tree: Option<UiNode>,
    /// Why nothing arrives.
    pub problem: Option<String>,
    pub outbox: Vec<Message>,
    /// What the person types into an input of their own, by its id. The host hears it with Enter.
    pub drafts: BTreeMap<String, String>,
    /// The window over there that the person wants to see: they clicked below a card in the talk.
    pub opens: Option<String>,
}

impl Shown {
    pub fn show(&mut self, window: UiNode) {
        self.window = window.id().unwrap_or_default().into();
        self.tree = Some(harmless(window));
    }

    /// Whether the widget is a document that is open over there.
    pub fn has_document(&self, widget: &str) -> bool {
        let node = self.tree.as_ref().and_then(|tree| tree.find(widget));
        matches!(node, Some(UiNode::Document { .. }))
    }

    /// Whether the message is only a letter more in an input of the person's own.
    fn keep_draft(&mut self, message: &Message) -> bool {
        let id = match message.text("arg") {
            Some(arg) => format!("{}:{arg}", message.msg_type),
            None => message.msg_type.clone(),
        };
        let input = self.tree.as_ref().and_then(|tree| tree.find(&id));
        let is_own = matches!(input, Some(UiNode::Input { own: true, .. }));
        let is_letter = is_own && message.payload["submit"] != true;
        match message.text("value") {
            Some(value) if is_letter => drop(self.drafts.insert(id, value.into())),
            _ => drop(self.drafts.remove(&id)),
        }
        is_letter
    }

    fn with_drafts(&self, mut tree: UiNode) -> UiNode {
        tree.each(&mut |node| {
            if let UiNode::Input { id, value, own: true, .. } = node {
                *value = self.drafts.get(id).cloned().unwrap_or_default();
            }
        });
        tree
    }

    pub fn title(&self) -> Option<String> {
        match &self.tree {
            Some(UiNode::Window { title, .. }) => Some(title.clone()),
            _ => None,
        }
    }
}

/// An agent can give it another look with a patch, which stays on this computer.
pub struct JoinedApp {
    title: String,
    shown: Rc<RefCell<Shown>>,
    hooks: LuaHooks,
}

impl JoinedApp {
    pub fn new(title: &str, shown: Rc<RefCell<Shown>>) -> Self {
        JoinedApp { title: title.into(), shown, hooks: LuaHooks::new() }
    }

    pub fn restore_patches(&mut self, state: &AppState) -> Result<(), OsError> {
        self.hooks.restore(&state.patches)
    }

    fn default_view(&self) -> UiNode {
        let shown = self.shown.borrow();
        if let Some(tree) = &shown.tree {
            return shown.with_drafts(tree.clone());
        }
        let line = match &shown.problem {
            Some(problem) => text(problem, TextStyle::Error),
            None => dim(tr("Connecting to the other computer…")),
        };
        window(&self.title, 440, 0, vec![line])
    }
}

impl App for JoinedApp {
    fn id(&self) -> &str {
        JOINED
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn icon(&self) -> IconName {
        IconName::Share
    }

    fn state_json(&self) -> Value {
        json!({})
    }

    fn available_messages(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        collect_messages(&self.view(), &mut names);
        names.into_iter().collect()
    }

    fn update(&mut self, msg: Message) -> Vec<Command> {
        if let Some(commands) = self.hooks.update(&self.state_json(), &msg) {
            return commands;
        }
        let mut shown = self.shown.borrow_mut();
        if shown.keep_draft(&msg) {
            return Vec::new();
        }
        if msg.msg_type == OPEN_CARD {
            shown.opens = msg.text("arg").map(String::from);
            return Vec::new();
        }
        // The results of commands are for the patch that wanted them.
        if msg.actor != Actor::System && shown.tree.is_some() && shown.problem.is_none() {
            let window_id = shown.window.clone();
            shown.outbox.push(Message { window_id, ..msg });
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
        AppState { model: json!({}), patches: self.hooks.patches().to_vec() }
    }

    fn restore(&mut self, state: &AppState) -> Result<(), OsError> {
        self.restore_patches(state)
    }

    /// The words belong to the host, so they are not in the events here.
    fn is_private(&self) -> bool {
        true
    }
}

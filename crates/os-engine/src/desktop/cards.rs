//! Apps in the talk of a workspace. The app has a window as always, which begins minimized. Its view
//! [`os_core::CARD`] is shown between the messages too, and what people do there goes to that window. So the card and the
//! window are one app, and undo and permissions work as everywhere.

use std::collections::BTreeMap;

use os_core::{Message, OsError, UiNode, tr};
use serde_json::json;

use super::screen::check_view;
use super::text;
use crate::apps::TALK_ID;
use crate::history::Author;
use crate::lua::app::error_text;
use crate::runtime::{Origin, Runtime};

/// What the ids of widgets in a card begin with: `card:<window>:<id>`.
const PREFIX: &str = "card";

impl Runtime {
    /// The cards of the windows in the workspaces here, by window.
    pub(super) fn cards(&self) -> BTreeMap<String, UiNode> {
        let own = self.spaces.iter().filter(|space| space.host.is_none());
        let windows = own.flat_map(|space| &space.windows).filter_map(|id| self.windows.get(id));
        let card = |window: &super::Window| {
            let view = window.app.card()?;
            let capabilities = window.app.capabilities();
            let checked = check_view(&view, &window.id, &capabilities, window.runs_agent_code());
            let children = match (checked, view) {
                (Ok(()), UiNode::Window { children, .. }) => children,
                (Err(error), _) => vec![error_text(&error)],
                _ => Vec::new(),
            };
            let mut card = UiNode::Column { gap: None, children };
            card.each(&mut |node| {
                if let Some(id) = node.id_mut().filter(|id| !id.is_empty()) {
                    *id = format!("{PREFIX}:{}:{id}", window.id);
                }
            });
            Some((window.id.clone(), card))
        };
        windows.filter_map(card).collect()
    }

    /// `os.put_card`, sent to a talk: opens an app in its workspace, and shows the card between the messages.
    pub(super) fn put_card(&mut self, message: &Message, by: &Author) -> Result<(), OsError> {
        let talk = &message.window_id;
        let app_id = text(message, "app")?;
        let space = self.space_of(talk).filter(|space| space.host.is_none());
        let space = space.map(|space| space.id.clone());
        let is_talk = self.app(talk).is_some_and(|app| app.id() == TALK_ID);
        let (Some(space), true) = (space, is_talk) else {
            return Err(OsError::Invalid("this is no talk of a workspace here".into()));
        };
        let infos = self.registry.infos().into_iter();
        let saved = self.saved_apps().into_iter().map(|app| app.info);
        if !infos.chain(saved).any(|info| info.id == app_id && info.has_card) {
            return Err(OsError::Invalid(tr("This app has nothing to show in a talk").into()));
        }
        // It opens where the talk is, also when the person is somewhere else, and nothing on their screen moves.
        let here = self.in_space.clone();
        let front = self.windows.front().map(|window| window.id.clone());
        self.go_to(Some(space));
        let before: Vec<String> = self.windows.iter().map(|window| window.id.clone()).collect();
        let result =
            self.open(&Message { payload: json!({ "app": app_id }), ..message.clone() }, by);
        let card = self.windows.front().map(|window| window.id.clone());
        if let Some(card) = card.filter(|_| result.is_ok()) {
            if !before.contains(&card) {
                self.windows.find_mut(&card)?.place.minimized = true;
            }
            let shown = json!({ "window": card });
            let shown = Message::new(message.actor.clone(), talk, "show_card", shown);
            self.enqueue(shown, Origin::Action(by.run.clone()));
        }
        self.go_to(here);
        if let Some(front) = front {
            self.windows.focus(&front)?;
        }
        result
    }
}

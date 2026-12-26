//! What stays out of the event bus, the journal and the timers: the words that somebody writes to a private
//! app such as Mail, whichever way they take. See [`os_core::App::is_private`].

use os_core::{Actor, App, Command, Message, OsError};
use serde_json::{Value, json};

use super::Runtime;

/// Stands for the name of a message that the app doesn't have, because it can be words too.
const UNKNOWN: &str = "unknown";
/// In a timer of the store. The words are only in memory, so they are gone after a restart.
const LEFT_OUT: &str = "left_out";

impl Runtime {
    pub(crate) fn is_private_window(&self, window_id: &str) -> bool {
        self.app(window_id).is_some_and(|app| app.is_private())
    }

    /// The name and the payload of a message as they are stored. `None` when nothing has to be left out.
    pub(crate) fn without_words(
        &self,
        actor: &Actor,
        window_id: &str,
        msg_type: &str,
        payload: &Value,
    ) -> Option<(String, Value)> {
        let (name, arg) = msg_type.split_once(':').map_or((msg_type, None), |(a, b)| (a, Some(b)));
        if let Some(app) = self.app(window_id).filter(|app| app.is_private()) {
            return Some((known_name(app, actor, name), json!({})));
        }
        if name != "os.open" || payload["message"].is_null() {
            return None;
        }
        // The first words for an app that opens.
        let app_id = payload["app"].as_str().or(payload["arg"].as_str()).or(arg)?;
        let app = self.registry.open(app_id).ok().filter(|app| app.is_private())?;
        let first = payload["message"]["msg_type"].as_str().unwrap_or_default();
        let mut kept = payload.clone();
        kept["message"] = json!({ "msg_type": known_name(app.as_ref(), actor, first) });
        Some((msg_type.into(), kept))
    }

    /// A command as it is stored, for somebody who asked for it in this window.
    pub(super) fn command_without_words(
        &self,
        actor: &Actor,
        window_id: &str,
        command: &Command,
    ) -> Option<Command> {
        let mut kept = command.clone();
        let (target, msg_type, payload) = match &mut kept {
            Command::Schedule { msg_type, payload, .. } => (None, msg_type, payload),
            Command::Send { window_id, msg_type, payload } => {
                (window_id.as_deref(), msg_type, payload)
            }
            _ => return None,
        };
        let target = target.unwrap_or(window_id);
        (*msg_type, *payload) = self.without_words(actor, target, msg_type, payload)?;
        Some(kept)
    }

    /// Keeps a message for later. The words for a private app never get into the store.
    pub(crate) fn add_timer(&mut self, due_ms: u64, message: &Message) -> Result<(), OsError> {
        let Message { actor, window_id, msg_type, payload } = message;
        let has_words = payload.as_object().is_some_and(|fields| !fields.is_empty());
        let kept = self.without_words(actor, window_id, msg_type, payload);
        let Some((msg_type, _)) = kept.filter(|(name, _)| has_words || name != msg_type) else {
            let id = self.store.add_timer(due_ms, message)?.id;
            // The store can use a number again.
            self.timer_words.remove(&id);
            return Ok(());
        };
        let payload = json!({ LEFT_OUT: true });
        let kept = Message::new(actor.clone(), window_id, msg_type, payload);
        let id = self.store.add_timer(due_ms, &kept)?.id;
        self.timer_words.insert(id, message.clone());
        Ok(())
    }

    /// The whole message of a timer that is due. `None` when its words are gone.
    pub(super) fn timer_message(&mut self, id: u64, message: Message) -> Option<Message> {
        let message = self.timer_words.remove(&id).unwrap_or(message);
        (message.payload[LEFT_OUT] != true).then_some(message)
    }

    pub(crate) fn forget_timer_words(&mut self, window_id: &str) {
        self.timer_words.retain(|_, message| message.window_id != window_id);
    }
}

/// What the widgets of the app send has a name of the app, but an agent can write anything.
fn known_name(app: &dyn App, actor: &Actor, name: &str) -> String {
    let is_known = !matches!(actor, Actor::Agent(_))
        || name.starts_with("os.")
        || app.available_messages().iter().any(|it| it == name);
    if is_known { name.into() } else { UNKNOWN.into() }
}

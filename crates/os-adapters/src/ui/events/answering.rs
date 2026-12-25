//! Answers to the questions of the agent box. A question comes while the person does something
//! else, so it never takes the keyboard, and for a moment it takes no answer either.

use os_core::{Desktop, Message, UiNode};
use serde_json::json;

use super::keys::TIME_TO_READ_MS;
use super::{Controller, Scene, os_message};
use crate::ui::agent_box::conversation_id;
use crate::ui::card::{
    BOX_ALLOW, BOX_ALWAYS, BOX_DENY, BOX_TRUST, covering, next_question, waiting,
};
use crate::ui::layout::{ALLOW, ALWAYS, DENY};
use crate::ui::view_state::{DESKTOP, WidgetKey};

/// Stands for the warning before YOLO, where a question has its id.
const WARNING: &str = "yolo";

/// Only questions in the box have this answer, because only an agent can read what it is about.
const TRUST: &str = "trust";

/// The card that shows in the agent box.
pub struct ShownCard {
    /// The id of its question, or [`WARNING`].
    id: String,
    since_ms: u64,
}

impl Controller {
    /// Opens the box for a new question, and notes since when the person can see it.
    pub(super) fn follow_card(&mut self, desktop: &Desktop, now_ms: u64) {
        let ids = || waiting(desktop).filter_map(UiNode::id).filter(|id| !id.is_empty());
        if ids().any(|id| !self.known_questions.iter().any(|known| known == id)) {
            self.view.agent_box.open = true;
        }
        self.known_questions = ids().map(String::from).collect();
        let it = &self.view.agent_box;
        let is_shown = it.open && it.found.is_empty() && covering(desktop).is_none();
        let is_warned = it.choosing.as_ref().is_some_and(|it| it.is_warned);
        let about = conversation_id(desktop, &self.view);
        let asked = || next_question(desktop, about).and_then(UiNode::id);
        let id = if is_warned { Some(WARNING) } else { asked() };
        let id = id.filter(|id| is_shown && !id.is_empty());
        if id == self.card.as_ref().map(|card| card.id.as_str()) {
            return;
        }
        self.card = id.map(|id| ShownCard { id: id.into(), since_ms: now_ms });
        // The keyboard may still be on an answer to the question before.
        if let Some(focus) = &self.view.focus
            && focus.window == DESKTOP
            && [BOX_DENY, BOX_ALLOW, BOX_ALWAYS, BOX_TRUST].contains(&focus.widget.as_str())
        {
            self.focus_on(WidgetKey::box_input());
        }
    }

    /// The buttons of the box come and go. When the one with the keyboard is gone, the input has it.
    pub(super) fn leave_what_is_gone(&mut self, scene: Scene) {
        if let Some(focus) = self.view.focus.as_ref().filter(|focus| focus.window == DESKTOP)
            && !scene.layout.agent_box.is_empty()
            && scene.layout.find(DESKTOP, &focus.widget).is_none()
        {
            self.focus_on(WidgetKey::box_input());
        }
    }

    /// One of the buttons on the card, unless the card has only just appeared.
    pub(super) fn answer_card(&self, button: &str, scene: Scene) -> Option<Message> {
        let card = self.card.as_ref()?;
        let answer = match button {
            BOX_DENY => DENY,
            BOX_ALLOW => ALLOW,
            BOX_ALWAYS => ALWAYS,
            BOX_TRUST => TRUST,
            _ => return None,
        };
        self.can_read_card(scene).then(|| answer_message(&card.id, answer))
    }

    /// Whether the card is there for long enough.
    pub(super) fn can_read_card(&self, scene: Scene) -> bool {
        let since_ms = self.card.as_ref().map(|card| card.since_ms);
        since_ms.is_some_and(|since_ms| scene.now_ms >= since_ms + TIME_TO_READ_MS)
    }
}

/// `answer` is [`DENY`], [`ALLOW`], [`ALWAYS`] or [`TRUST`].
pub fn answer_message(question: &str, answer: &str) -> Message {
    let msg_type = if answer == DENY { "os.deny" } else { "os.permit" };
    let mut payload = json!({ "arg": question });
    if [ALWAYS, TRUST].contains(&answer) {
        payload[answer] = true.into();
    }
    os_message(DESKTOP, msg_type, payload)
}

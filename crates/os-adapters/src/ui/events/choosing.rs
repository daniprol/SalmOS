//! Changing the mode in the agent box.

use os_core::{Desktop, Message, Mode, UiNode};
use serde_json::json;

use super::{Controller, Key, Scene, os_message};
use crate::ui::agent_box::conversation_id;
use crate::ui::mode::{
    BOX_NO_YOLO, BOX_START_YOLO, BOX_UNDO_YOLO, Choosing, MODE, mode, mode_of_row, mode_rows,
};
use crate::ui::view_state::{DESKTOP, WidgetKey};

impl Controller {
    /// The mode, a row of the choice, or an answer to the warning.
    pub(super) fn press_mode(&mut self, button: &str, scene: Scene) -> Option<Message> {
        let conversation = conversation_id(scene.desktop, &self.view).to_string();
        let choosing = self.view.agent_box.choosing.take();
        // The row goes away, and the person goes on writing.
        self.focus_on(WidgetKey::box_input());
        match button {
            // Only the person at the computer decides this, and only their screen can search.
            MODE if choosing.is_none() && self.view.agent_box.can_search => {
                self.forget_found();
                self.view.agent_box.choosing = Some(Choosing { conversation, is_warned: false });
                None
            }
            MODE | BOX_NO_YOLO => None,
            BOX_START_YOLO if !self.can_read_card(scene) => {
                self.view.agent_box.choosing = choosing;
                self.focus_on(WidgetKey::new(DESKTOP, BOX_START_YOLO));
                None
            }
            BOX_START_YOLO => {
                let it = choosing.filter(|it| it.is_warned)?;
                let yolo = json!({ "id": it.conversation, "mode": Mode::Yolo, "understood": true });
                Some(os_message(DESKTOP, "os.mode", yolo))
            }
            BOX_UNDO_YOLO => {
                let all = json!({ "conversation": conversation });
                Some(os_message(DESKTOP, "os.undo_run", all))
            }
            row => match mode_of_row(row)? {
                wanted if mode(scene.desktop, &self.view) == Some(wanted) => None,
                Mode::Yolo => {
                    self.view.agent_box.choosing = Some(Choosing { conversation, is_warned: true });
                    None
                }
                wanted => {
                    let payload = json!({ "id": conversation, "mode": wanted });
                    Some(os_message(DESKTOP, "os.mode", payload))
                }
            },
        }
    }

    /// Up and Down go through the rows of the choice, from the one that counts now.
    pub(super) fn move_in_choice(&mut self, key: Key, scene: Scene) -> bool {
        let choosing = self.view.agent_box.choosing.as_ref().filter(|it| !it.is_warned);
        let (Some(choosing), Key::Up | Key::Down) = (choosing, key) else { return false };
        let Some(now) = mode(scene.desktop, &self.view) else { return false };
        let rows = mode_rows(now, scene.desktop, &self.view, choosing);
        let ids: Vec<&str> = rows.iter().filter_map(UiNode::id).collect();
        let is_focused = |id: &&str| self.view.is_focused(DESKTOP, id);
        let is_now = |id: &&str| mode_of_row(id) == Some(now);
        let at = ids.iter().position(is_focused).or_else(|| ids.iter().position(is_now));
        let step = if key == Key::Down { 1 } else { ids.len() - 1 };
        let next = ids[(at.unwrap_or(0) + step) % ids.len()];
        self.focus_on(WidgetKey::new(DESKTOP, next));
        true
    }

    /// The choice is about one conversation, so it ends when the box is about another one.
    pub(super) fn follow_choice(&mut self, desktop: &Desktop) {
        let id = conversation_id(desktop, &self.view);
        self.view.agent_box.choosing.take_if(|it| it.conversation != id);
    }
}

//! Changing the mode in the agent box.

use os_core::{Desktop, Message, Mode};
use serde_json::json;

use super::{Controller, Scene, os_message};
use crate::ui::agent_box::conversation_id;
use crate::ui::mode::{
    BOX_NO_YOLO, BOX_START_YOLO, BOX_UNDO_YOLO, Choosing, MODE, mode, mode_of_row,
};
use crate::ui::view_state::DESKTOP;

impl Controller {
    /// The mode, a row of the choice, or an answer to the warning.
    pub(super) fn press_mode(&mut self, button: &str, scene: Scene) -> Option<Message> {
        let conversation = conversation_id(scene.desktop, &self.view).to_string();
        let choosing = self.view.agent_box.choosing.take();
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

    /// The choice is about one conversation, so it ends when the box is about another one.
    pub(super) fn follow_choice(&mut self, desktop: &Desktop) {
        let id = conversation_id(desktop, &self.view);
        self.view.agent_box.choosing.take_if(|it| it.conversation != id);
    }
}

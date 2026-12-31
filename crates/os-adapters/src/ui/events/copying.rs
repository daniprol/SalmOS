//! Work on a copy: the choice for the next requests, and the buttons below an answer.

use os_core::{Message, Run};
use serde_json::{Value, json};

use super::asking::open_app;
use super::{Controller, Scene, os_message};
use crate::ui::agent_box::{conversation_id, number_of, shown};
use crate::ui::on_copy::{COPY, DISCARD_COPY, KEEP_COPY, LOOK_AT_COPY, copies, copy_of, waiting};
use crate::ui::view_state::{DESKTOP, WidgetKey};

impl Controller {
    pub(super) fn press_copy(&mut self, button: &str, scene: Scene) -> Option<Message> {
        let copy = || copy_of(shown(scene.desktop, &self.view)?, scene.desktop);
        match button {
            LOOK_AT_COPY => {
                let show = open_app("agents", "show", json!({ "copy": copy()?.id }));
                self.close_box();
                Some(show)
            }
            KEEP_COPY => {
                Some(os_message(DESKTOP, "os.keep_branch", json!({ "branch": copy()?.id })))
            }
            DISCARD_COPY => {
                Some(os_message(DESKTOP, "os.discard_branch", json!({ "branch": copy()?.id })))
            }
            _ => {
                let count = number_of(COPY, button)?;
                self.choose_copies(count, scene);
                None
            }
        }
    }

    /// With 0 the agent works on the person's files again.
    fn choose_copies(&mut self, count: usize, scene: Scene) {
        let conversation = conversation_id(scene.desktop, &self.view).to_string();
        let it = &mut self.view.agent_box;
        it.choosing = None;
        // Without a word from the person, the OS would go on with the copy that waits.
        if count == 0 && waiting(scene.desktop, &conversation).is_none() {
            it.copies.remove(&conversation);
        } else {
            it.copies.insert(conversation, count);
        }
        self.focus_on(WidgetKey::box_input());
    }

    /// The payload of `os.ask`, also when the person tries it once more.
    pub(super) fn request(&self, prompt: &str, conversation: &str) -> Value {
        let mut payload = json!({ "prompt": prompt });
        if let Some(copies) = copies(&self.view, conversation) {
            payload["copies"] = copies.into();
        }
        payload
    }

    pub(super) fn ask_again(&mut self, run: &Run) -> Message {
        self.view.agent_box.answer = None;
        if let Some(fill) = &run.fill {
            return os_message(&run.window_id, "os.fill", json!(fill));
        }
        let mut request = self.request(&run.request, &run.conversation);
        if run.goes_on && !run.brings {
            request["go_on"] = true.into();
        }
        os_message(&run.window_id, "os.ask", request)
    }
}

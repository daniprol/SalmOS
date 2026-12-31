//! Work on a copy: the choice for the next requests, and the buttons below an answer.

use os_core::{Desktop, Message, Run};
use serde_json::{Value, json};

use super::asking::open_app;
use super::{Controller, Scene, os_message};
use crate::ui::agent_box::{conversation_id, number_of, shown};
use crate::ui::mode::Choosing;
use crate::ui::on_copy::{COPY, DISCARD_COPY, KEEP_COPY, LOOK_AT_COPY, copies, copy_of, waiting};
use crate::ui::view_state::{DESKTOP, WidgetKey};
use crate::ui::with_other::{WITH, chosen};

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
        if count > 1 {
            // Only the agent of SalmOS tries it several times.
            it.with.remove(&conversation);
        }
        // Without a word from the person, the OS would go on with the copy that waits.
        if count == 0 && waiting(scene.desktop, &conversation).is_none() {
            it.copies.remove(&conversation);
        } else {
            it.copies.insert(conversation, count);
        }
        self.focus_on(WidgetKey::box_input());
    }

    /// A row such as `box.with:codex`. The one that is chosen already, and the chip, go back to the agent of SalmOS.
    pub(super) fn choose_other(&mut self, button: &str, scene: Scene) {
        let conversation = conversation_id(scene.desktop, &self.view).to_string();
        let id = button.strip_prefix(WITH).and_then(|rest| rest.strip_prefix(':'));
        let it = &mut self.view.agent_box;
        it.choosing = None;
        // The copy that waits is the one that it goes on with, and else it gets a new one.
        it.copies.remove(&conversation);
        let before = it.with.remove(&conversation);
        if let Some(id) = id.filter(|id| before.as_deref() != Some(id)) {
            it.with.insert(conversation, id.into());
        } else if !scene.desktop.agent.connected {
            // There is nobody to go back to, only others to choose.
            it.choosing = Some(Choosing { conversation, is_warned: false });
        }
        self.focus_on(WidgetKey::box_input());
    }

    /// The payload of `os.ask`, also when the person tries it once more.
    pub(super) fn request(&self, prompt: &str, conversation: &str, desktop: &Desktop) -> Value {
        let mut payload = json!({ "prompt": prompt });
        if let Some(copies) = copies(&self.view, conversation) {
            payload["copies"] = copies.into();
        }
        if let Some(other) = chosen(desktop, &self.view, conversation) {
            payload["with"] = json!(other.id);
        }
        payload
    }

    pub(super) fn ask_again(&mut self, run: &Run, desktop: &Desktop) -> Message {
        self.view.agent_box.answer = None;
        if let Some(fill) = &run.fill {
            return os_message(&run.window_id, "os.fill", json!(fill));
        }
        let mut request = self.request(&run.request, &run.conversation, desktop);
        if run.goes_on && !run.brings {
            request["go_on"] = true.into();
        }
        os_message(&run.window_id, "os.ask", request)
    }
}

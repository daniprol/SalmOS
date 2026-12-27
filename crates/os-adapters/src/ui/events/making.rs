//! Makes an app from a finished request: the button below its answer, and the one question that comes
//! after it in the agent box.

use os_core::{Desktop, Message, Run};
use serde_json::json;

use super::{Controller, os_message};
use crate::ui::agent_box::making;
use crate::ui::view_state::{Caret, DESKTOP, WidgetKey};

impl Controller {
    /// The box asks what should be different each time. The answer comes back when they leave this.
    pub(super) fn start_making(&mut self, run: &Run) {
        self.view.agent_box.making = Some(run.id.clone());
        self.view.agent_box.choosing = None;
        self.view.pointed = None;
        self.talk.until_ms = None;
        self.forget_found();
        self.focus_on(WidgetKey::box_input());
    }

    /// Enter while the box asks that. Without words, the agent decides. `None` when the box is there
    /// for something else.
    pub(super) fn order_app(&mut self, desktop: &Desktop) -> Option<Message> {
        let run = making(desktop, &self.view)?.id.clone();
        let it = &mut self.view.agent_box;
        let mut order = json!({ "run": run });
        let wish = std::mem::take(&mut it.draft);
        if !wish.trim().is_empty() {
            order["goal"] = json!(wish.trim());
        }
        it.making = None;
        it.answer = None;
        (self.view.caret, self.cleared_draft) = (Caret::default(), None);
        Some(os_message(DESKTOP, "os.build", order))
    }
}

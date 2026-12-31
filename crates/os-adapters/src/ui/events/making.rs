//! Makes an app from a finished request: the button below its answer, and the one question that comes
//! after it in the agent box. A skill needs no question, and begins like a request.

use os_core::skill::skill_id;
use os_core::{Desktop, Message, Run, tr};
use serde_json::json;

use super::typing::caret_at_end;
use super::{Controller, os_message};
use crate::ui::agent_box::{MAKE_A_SKILL, making};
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

    /// The agent writes down how it did this, so that it does it the same way the next time.
    pub(super) fn ask_for_skill(&mut self, run: &Run, desktop: &Desktop) -> Message {
        self.view.agent_box.answer = None;
        let wish =
            tr("Make a skill from what you just did, so that you can do it again the same way.");
        let words = format!("{MAKE_A_SKILL} {wish}");
        let request = self.request(&words, &run.conversation, desktop);
        os_message(&run.window_id, "os.ask", request)
    }

    /// A button in a window that opens the box with the name of a skill, ready for more words. It takes nothing else,
    /// so no app can put its own words there.
    pub(super) fn start_with_skill(&mut self, name: &str, desktop: &Desktop) {
        if name.is_empty() || skill_id(name) != name {
            return;
        }
        self.open_box(desktop);
        let it = &mut self.view.agent_box;
        (it.draft, it.about_desktop) = (format!("/{name} "), true);
        self.view.caret = caret_at_end();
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

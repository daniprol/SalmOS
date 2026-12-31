//! The window in which the person follows a work: the one that the agent made for it, or a small one of SalmOS. What it
//! says about the work is a part of the app Agents, so the code of an agent can't make it up.

use os_core::{OsError, SavedWindow, tr};
use serde_json::json;

use crate::apps::AGENTS_ID;
use crate::history::Author;
use crate::runtime::Runtime;

/// The part of Agents that shows one work.
pub(crate) const WORK_PART: &str = "work";

/// The code of a window with nothing but that part.
fn plain_window(title: &str) -> String {
    let title = json!(title);
    format!(
        "app = {{ title = {title}, icon = \"clock\", capabilities = {{ \"show_apps\" }} }}\n\
         function update(m) return m end\n\
         function view(m)\n  \
           return Window {{ title = {title}, w = 460, h = 560, children = {{\n    \
             Part {{ id = \"work\", app = \"{AGENTS_ID}\", part = \"{WORK_PART}\", show = \"\" }},\n  \
           }} }}\n\
         end\n"
    )
}

impl Runtime {
    /// Whether the agent made this window, so that it can show a work.
    pub(crate) fn is_window_for_matter(&self, id: &str) -> bool {
        self.windows.get(id).is_some_and(|it| it.source.is_some() && it.trial.is_none())
    }

    /// Says which window shows a work after a round, and opens one when there is none.
    pub(super) fn show_matter_in(&mut self, id: u64, window_id: &str, run: &str) {
        let Some(matter) = self.matters.find(id) else { return };
        if !window_id.is_empty() {
            matter.window = window_id.into();
        }
        if matter.window.is_empty() {
            let title = matter.title.clone();
            let opened = self.open_app_from_source(Author::run(run), &title, &plain_window(&title));
            match opened {
                Ok(window) => {
                    if let Some(matter) = self.matters.find(id) {
                        matter.window = window;
                    }
                }
                Err(error) => self.show_error("", error.to_string()),
            }
        }
        self.keep_window_of(id);
    }

    /// Remembers how the window is now, because the person can close it.
    fn keep_window_of(&mut self, id: u64) {
        let Some(matter) = self.matters.find(id) else { return };
        let window = matter.window.clone();
        let saved = self.windows.get(&window).map(|window| window.save());
        if let (Some(matter), Some(saved)) = (self.matters.find(id), saved) {
            matter.saved = Some(saved);
        }
    }

    /// Brings the window of a work to the front, also when it was closed. `quietly` leaves it in the taskbar.
    pub(super) fn open_matter(&mut self, id: u64, quietly: bool) -> Result<(), OsError> {
        let Some(matter) = self.matters.find(id) else { return Ok(()) };
        let window = matter.window.clone();
        if self.windows.get(&window).is_some() {
            return if quietly { Ok(()) } else { self.windows.focus(&window) };
        }
        let Some(mut saved) = matter.saved.clone() else {
            return Err(OsError::Invalid("the window of this work is gone".into()));
        };
        // Undo can still open the old one again, with its own id.
        let history = &self.history;
        let new = self.windows.free_id(&saved.app_id, |id| history.knows_window(id));
        saved.id.clone_from(&new);
        saved.place.minimized = quietly;
        self.reopen(SavedWindow { view_of: None, ..saved }, &[])?;
        if let Some(matter) = self.matters.find(id) {
            matter.window = new;
        }
        self.save_matters();
        Ok(())
    }

    /// Tells the person that a work needs them or is over. Not when they were just there.
    pub(super) fn tell_need(&mut self, id: u64, was_alone: bool) {
        let Some(matter) = self.matters.find(id).filter(|_| was_alone) else { return };
        let is_over = matter.state == os_core::MatterState::Over;
        if matter.needs.is_empty() && !is_over {
            return;
        }
        let title = matter.title.clone();
        let words = match matter.needs.as_str() {
            "" if matter.said.is_empty() => tr("It is done").to_string(),
            "" => matter.said.clone(),
            needs => needs.into(),
        };
        let told = self.open_matter(id, true).and_then(|()| {
            let window = self.matters.find(id).map(|it| it.window.clone()).unwrap_or_default();
            self.notify(&window, &title, &words)
        });
        if let Err(error) = told {
            self.show_error("", error.to_string());
        }
    }
}

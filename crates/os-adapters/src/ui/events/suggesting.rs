//! Ideas for what to do next: asking for them, choosing one, and what the person has selected, which the
//! ideas are about then. The engine asks the model, see `os_engine::harness`.

use os_core::{Desktop, IdeasState, Message};
use serde_json::json;

use super::text::TextEdit;
use super::{Controller, Key, Scene, chat_log, os_message, terminal};
use crate::ui::agent_box::{about_window, ideas_here};
use crate::ui::card::covering;
use crate::ui::view_state::{IdeasHere, WidgetKey};

impl Controller {
    /// The shortcut for ideas, and the button for them in the box. Once more is a wish for others.
    pub(super) fn suggest(&mut self, scene: Scene) -> Option<Message> {
        let desktop = scene.desktop;
        let selected = match self.view.agent_box.ideas.take() {
            // The keyboard is in the box by now, so nothing in the window is selected any more.
            Some(before) => before.selected,
            None => self.selected_text(scene).filter(|text| !text.trim().is_empty()),
        };
        self.open_box(desktop);
        if !desktop.agent.connected || covering(desktop).is_some() {
            // The box says so.
            return None;
        }
        self.forget_found();
        self.talk.until_ms = None;
        self.view.pointed = None;
        let it = &mut self.view.agent_box;
        (it.is_grown, it.is_pointing, it.answer) = (false, false, None);
        (it.choosing, it.making) = (None, None);
        let payload = selected.as_ref().map_or(json!({}), |text| json!({ "selected": text }));
        it.ideas = Some(IdeasHere { picked: 0, selected });
        Some(os_message(about_window(desktop, &self.view), "os.suggest", payload))
    }

    /// Up and Down go through the ideas. Returns false when there are none to choose from.
    pub(super) fn move_in_ideas(&mut self, key: Key, desktop: &Desktop) -> bool {
        let count = match ideas_here(desktop, &self.view).map(|(ideas, _)| &ideas.state) {
            Some(IdeasState::Found(found)) if !found.is_empty() => found.len(),
            _ => return false,
        };
        if let Some(here) = &mut self.view.agent_box.ideas {
            let next = if key == Key::Up { here.picked.saturating_sub(1) } else { here.picked + 1 };
            here.picked = next.min(count - 1);
        }
        true
    }

    /// The number of the idea that Enter chooses.
    pub(super) fn picked_idea(&self, desktop: &Desktop) -> Option<usize> {
        let (ideas, here) = ideas_here(desktop, &self.view)?;
        matches!(&ideas.state, IdeasState::Found(found) if here.picked < found.len())
            .then_some(here.picked)
    }

    /// The box stays when the agent has something to do now, and shows how it goes.
    pub(super) fn accept_idea(&mut self, index: usize, desktop: &Desktop) -> Option<Message> {
        let (ideas, _) = ideas_here(desktop, &self.view)?;
        let IdeasState::Found(found) = &ideas.state else { return None };
        let asks_agent = !found.get(index)?.request.is_empty();
        let accept = os_message(&ideas.window_id, "os.accept_idea", json!({ "index": index }));
        if asks_agent {
            self.view.agent_box.ideas = None;
            self.focus_on(WidgetKey::box_input());
        } else {
            self.close_box();
        }
        Some(accept)
    }

    /// What the person selected in the window with the keyboard, or in what a terminal or a chat shows. Not
    /// what the OS selected for them, such as the address of a page.
    fn selected_text(&self, scene: Scene) -> Option<String> {
        if self.is_in_box() || self.secret.is_some() || self.offers_all {
            return None;
        }
        let selected =
            self.view.selected.as_ref().filter(|it| Some(&*it.key.window) == scene.front());
        if let Some(selected) = selected {
            let terminal = terminal::part_of(scene, &selected.key);
            let chat = chat_log::part_of(scene, &selected.key);
            let text = terminal.map(|part| &part.text[part.selection.clone()]);
            let text = text.or_else(|| chat.map(|part| &part.text[part.selection.clone()]));
            if let Some(text) = text.filter(|text| !text.is_empty()) {
                return Some(text.into());
            }
        }
        if let Some(text) = self.selected_in_document(scene) {
            return Some(text);
        }
        let field = self.focused_field(scene.desktop)?;
        Some(TextEdit::new(field.text(), self.view.caret).selected_text())
    }
}

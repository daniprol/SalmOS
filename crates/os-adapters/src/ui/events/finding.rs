//! The results in the agent box: which words to search for, which result is highlighted, and
//! opening it. The search itself is not on this side of the screen.

use os_core::{Desktop, Found, Message};

use super::typing::caret_at_end;
use super::{Controller, Key};
use crate::ui::view_state::MAX_FOUND;
use crate::ui::with_other::can_ask;

/// What the controller remembers about the search.
#[derive(Default)]
pub struct Finder {
    /// The words of the last search. `None` while the box is closed.
    searched: Option<String>,
    /// The person has not seen anything for these words yet.
    is_fresh: bool,
}

impl Controller {
    /// The words to search for, when they are others than the last time. Opening the box is a search
    /// without words, so that the files can be listed before the first letter.
    pub fn new_search(&mut self) -> Option<String> {
        if !self.view.agent_box.open {
            self.finder.searched = None;
            return None;
        }
        // An earlier request that came back is not a search, and neither is a long text or an answer
        // in a conversation.
        let draft = self.view.agent_box.draft.trim();
        let it = &self.view.agent_box;
        let is_answer = it.is_grown || it.making.is_some();
        let is_talk = self.is_recalling() || is_answer || draft.contains('\n');
        let words = if is_talk { "" } else { draft };
        if self.finder.searched.as_deref() == Some(words) {
            return None;
        }
        self.finder = Finder { searched: Some(words.into()), is_fresh: true };
        self.finder.searched.clone()
    }

    /// Shows what the search found for the words of [`Controller::new_search`].
    ///
    /// Enter must do what the person saw. So a result is only highlighted by itself together with
    /// the first ones for these words, and results that come later never move the highlight. Without
    /// an agent there is nobody to ask by mistake, so there the first one is always highlighted.
    pub fn show_found(&mut self, mut found: Vec<Found>, desktop: &Desktop) {
        found.truncate(MAX_FOUND);
        let is_alone = !can_ask(desktop, &self.view);
        let it = &mut self.view.agent_box;
        let is_first = std::mem::take(&mut self.finder.is_fresh);
        it.picked = if is_first || (is_alone && it.found.is_empty()) {
            let is_meant = |first: &Found| first.by_name || is_alone;
            found.first().is_some_and(is_meant).then_some(0)
        } else {
            let picked = it.picked.and_then(|index| it.found.get(index));
            let is_same =
                |new: &Found, old: &Found| (&new.message, &new.fill) == (&old.message, &old.fill);
            picked.and_then(|old| found.iter().position(|new| is_same(new, old)))
        };
        (it.can_search, it.found) = (true, found);
    }

    /// Up and Down go through the results. Below the last one is the row that asks the agent.
    /// Returns false when there are no results.
    pub(super) fn move_pick(&mut self, key: Key) -> bool {
        let it = &mut self.view.agent_box;
        let count = it.found.len();
        if count == 0 {
            return false;
        }
        let at = it.picked.unwrap_or(count);
        let next = if key == Key::Up { at.saturating_sub(1) } else { at + 1 };
        it.picked = (next < count).then_some(next);
        true
    }

    /// Opens a result. The box has done its work then, unless the result only completes the request.
    pub(super) fn open_found(&mut self, index: usize) -> Option<Message> {
        let Found { message, fill, .. } = self.view.agent_box.found.get(index)?.clone();
        if let Some(text) = fill {
            self.view.agent_box.draft = text;
            self.view.caret = caret_at_end();
            self.forget_found();
            return None;
        }
        self.view.agent_box.draft.clear();
        self.cleared_draft = None;
        self.close_box();
        Some(message)
    }

    pub(super) fn forget_found(&mut self) {
        (self.view.agent_box.found, self.view.agent_box.picked) = (Vec::new(), None);
    }
}

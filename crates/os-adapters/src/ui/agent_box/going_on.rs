//! The row "Go on with the rest", after the person did something by hand in the window in front. The box is empty
//! then, so Enter chooses it: Ctrl+K, Enter. As soon as they write, it is gone.

use os_core::{ButtonKind, Desktop, IconName, UiNode, tr};

use super::{GO_ON, about_window, conversation};
use crate::ui::card::{covering, question};
use crate::ui::view_state::ViewState;

/// Whether the box offers it now. Never on a guest's screen: it is about the work of the person here.
pub fn offers_to_go_on(desktop: &Desktop, view: &ViewState) -> bool {
    let (it, about) = (&view.agent_box, about_window(desktop, view));
    let is_empty = it.draft.is_empty() && it.found.is_empty() && view.pointed.is_none();
    let is_free = !it.is_grown && !it.is_pointing && it.answer.is_none() && it.ideas.is_none();
    let is_usual = it.choosing.is_none() && it.making.is_none();
    let is_ready = desktop.agent.connected && desktop.agent.paused.is_none();
    is_empty
        && is_free
        && is_usual
        && it.can_search
        && is_ready
        // They come with a question of the person.
        && view.agent_box.files.is_empty()
        && desktop.agent.can_go_on.as_deref() == Some(about)
        && covering(desktop).is_none()
        && question(desktop, about).is_none()
        && !conversation(desktop, view).any(|run| run.outcome.is_open())
}

pub(super) fn row() -> UiNode {
    let mut row = UiNode::button(GO_ON, tr("Go on with the rest"), ButtonKind::Normal);
    if let UiNode::Button { icon, active, tip, .. } = &mut row {
        (*icon, *active) = (Some(IconName::Agent), true);
        *tip = tr("In the same way as what you just did here").into();
    }
    row
}

//! Codex or Claude Code instead of the agent of SalmOS, in the agent box: the choice for the next requests of a
//! conversation. The box offers only those that are ready. Settings says how to get them.

use os_core::{ButtonKind, Desktop, IconName, OtherAgent, UiNode, tr, tr_with};

use super::agent_box::{chip as chip_of, conversation_id};
use super::view_state::ViewState;

/// The chip with the name, and a click on it drops the choice. With an id after it, such as `box.with:codex`, it is
/// a row of the choice.
pub const WITH: &str = "box.with";

/// Who does the next request of a conversation, when it is not the agent of SalmOS. Without that one, the box takes
/// the first of the others.
pub fn chosen<'d>(
    desktop: &'d Desktop,
    view: &ViewState,
    conversation: &str,
) -> Option<&'d OtherAgent> {
    let others = offered(desktop, view, conversation);
    let id = view.agent_box.with.get(conversation);
    let first = others.first().filter(|_| !desktop.agent.connected);
    others.iter().find(|it| Some(&it.id) == id).or(first)
}

/// Only for the person at this computer. An app that is being built has an agent of its own.
fn offered<'d>(desktop: &'d Desktop, view: &ViewState, conversation: &str) -> &'d [OtherAgent] {
    let is_offered = view.agent_box.can_search && !conversation.starts_with("build:");
    if is_offered { &desktop.agent.others } else { &[] }
}

/// Whether anybody does what the person writes in the box.
pub fn can_ask(desktop: &Desktop, view: &ViewState) -> bool {
    let about = conversation_id(desktop, view);
    desktop.agent.connected || chosen(desktop, view, about).is_some()
}

/// One row for each of them.
pub fn rows(desktop: &Desktop, view: &ViewState, conversation: &str) -> Vec<UiNode> {
    let now = chosen(desktop, view, conversation);
    let row = |it: &OtherAgent| {
        let label = tr_with("Let {name} do it", &[("name", &it.name)]);
        let mut row = UiNode::button(&format!("{WITH}:{}", it.id), &label, ButtonKind::Normal);
        if let UiNode::Button { icon, active, tip, .. } = &mut row {
            (*icon, *active) = (Some(IconName::Terminal), now == Some(it));
            *tip = tr("It works on a copy of your files, and you keep what you like").into();
        }
        row
    };
    offered(desktop, view, conversation).iter().map(row).collect()
}

/// The chip with who does it.
pub fn chip(desktop: &Desktop, view: &ViewState, conversation: &str) -> Option<UiNode> {
    let it = chosen(desktop, view, conversation)?;
    let mut chip = chip_of(WITH, &it.name, Some(IconName::Terminal));
    if let UiNode::Button { tip, .. } = &mut chip
        && !desktop.agent.connected
    {
        *tip = tr("It works on a copy of your files, and you keep what you like").into();
    }
    Some(chip)
}

//! Work on a copy, in the agent box: the choice for the next requests, and below an answer what the agent
//! changed on its copy. The app Agents shows all of it.

use os_core::{Branch, BranchState, ButtonKind, Desktop, IconName, Run, UiNode, tr, tr_with};

use super::agent_box::numbered;
use super::view_state::ViewState;
use super::with_other;

/// With a number after it, it chooses how many copies the next requests get. See
/// [`super::view_state::BoxState::copies`].
pub const COPY: &str = "box.copy";
/// The chip says that the agent works on a copy, and a click on it drops that.
pub const DROP_COPY: &str = "box.copy:0";
pub const LOOK_AT_COPY: &str = "box.look_at_copy";
pub const KEEP_COPY: &str = "box.keep_copy";
pub const DISCARD_COPY: &str = "box.discard_copy";

/// How many attempts the person can ask for. More would only cost more.
const ATTEMPTS: usize = 3;

/// How many copies a request gets: what the person chose for its conversation. `None` leaves it to the OS,
/// which goes on with a copy that waits there.
pub fn copies(view: &ViewState, conversation: &str) -> Option<usize> {
    view.agent_box.copies.get(conversation).copied()
}

/// The copy that waits for the person in a conversation. `None` for several, as after three attempts: the
/// next request can't go on in all of them.
pub fn waiting<'d>(desktop: &'d Desktop, conversation: &str) -> Option<&'d Branch> {
    let is_open = |it: &&Branch| it.conversation == conversation && is_ready(it);
    let mut open = desktop.agent.branches.iter().filter(is_open);
    open.next().filter(|_| open.next().is_none())
}

fn is_ready(branch: &Branch) -> bool {
    branch.state == BranchState::Ready
}

/// Whether the next request goes on in the copy that waits.
pub fn goes_on(desktop: &Desktop, view: &ViewState, conversation: &str) -> bool {
    let is_wanted = matches!(copies(view, conversation), None | Some(1));
    view.agent_box.can_search && is_wanted && waiting(desktop, conversation).is_some()
}

/// The rows below the modes. An app that is being built has a folder of its own already.
pub fn copy_rows(view: &ViewState, conversation: &str) -> Vec<UiNode> {
    if conversation.starts_with("build:") {
        return Vec::new();
    }
    let row = |count: usize, label: &str, name| {
        let mut row = UiNode::button(&numbered(COPY, count), label, ButtonKind::Normal);
        if let UiNode::Button { icon, active, .. } = &mut row {
            (*icon, *active) = (Some(name), copies(view, conversation) == Some(count));
        }
        row
    };
    vec![
        row(1, tr("Work on a copy"), IconName::Copy),
        row(ATTEMPTS, tr("Try it three times"), IconName::Shapes),
    ]
}

/// What the chip says. `None` when the agent works on the person's files.
pub fn chip_label(
    desktop: &Desktop,
    view: &ViewState,
    conversation: &str,
) -> Option<(&'static str, IconName)> {
    if goes_on(desktop, view, conversation) {
        return Some((tr("On the same copy"), IconName::Copy));
    }
    if with_other::chosen(desktop, view, conversation).is_some() {
        // They always do.
        return None;
    }
    match copies(view, conversation)? {
        0 => None,
        1 => Some((tr("On a copy"), IconName::Copy)),
        _ => Some((tr("Three attempts"), IconName::Shapes)),
    }
}

/// The copies of a request that wait for the person: its own, or one of each attempt.
fn copies_of<'d>(run: &Run, desktop: &'d Desktop) -> Vec<&'d Branch> {
    let is_attempt = |it: &Branch| it.attempt.as_ref().is_some_and(|it| it.of == run.id);
    let branches = desktop.agent.branches.iter().filter(|it| is_ready(it));
    branches.filter(|it| it.run == run.id || is_attempt(it)).collect()
}

/// The first copy to look at.
pub fn copy_of<'d>(run: &Run, desktop: &'d Desktop) -> Option<&'d Branch> {
    copies_of(run, desktop).first().copied()
}

/// Such as `On a copy: 3 changed, 1 new, 1 deleted. Your files are as before.`
pub fn line(run: &Run, desktop: &Desktop) -> Option<String> {
    let copies = copies_of(run, desktop);
    let copy = copies.first()?;
    if copy.attempt.is_some() {
        return Some(match copies.len() {
            1 => tr("One attempt is ready. Your files are as before.").into(),
            count => tr_with(
                "{count} attempts are ready. Your files are as before.",
                &[("count", &count)],
            ),
        });
    }
    let changed = &copy.changed;
    let parts = [
        (changed.changed > 0).then(|| tr_with("{count} changed", &[("count", &changed.changed)])),
        (changed.added > 0).then(|| tr_with("{count} new", &[("count", &changed.added)])),
        (changed.removed > 0).then(|| tr_with("{count} deleted", &[("count", &changed.removed)])),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    let what = [("changes", &parts.join(", ") as &dyn std::fmt::Display)];
    Some(tr_with("On a copy: {changes}. Your files are as before.", &what))
}

/// What the person can do with it here. One of several attempts is chosen where all of them show.
pub fn buttons(run: &Run, desktop: &Desktop) -> Vec<UiNode> {
    let Some(copy) = copy_of(run, desktop) else { return Vec::new() };
    let primary = |label| UiNode::button(LOOK_AT_COPY, label, ButtonKind::Primary);
    if copy.attempt.is_some() {
        return vec![primary(tr("Compare them"))];
    }
    let mut keep = UiNode::button(KEEP_COPY, tr("Keep all"), ButtonKind::Normal);
    if let UiNode::Button { disabled, tip, .. } = &mut keep {
        *disabled = copy.changed.conflicts > 0;
        *tip = match copy.changed.conflicts {
            0 => String::new(),
            1 => tr("You changed 1 of these files too. Look at it first").into(),
            count => tr_with(
                "You changed {count} of these files too. Look at them first",
                &[("count", &count)],
            ),
        };
    }
    let discard = UiNode::button(DISCARD_COPY, tr("Discard"), ButtonKind::Normal);
    vec![primary(tr("Look at it")), keep, discard]
}

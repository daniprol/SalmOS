//! The answer in the agent box, and the buttons below it.

use os_core::{ButtonKind, Desktop, NeededService, NeededState, Outcome, Run, UiNode, tr, tr_with};

use super::{
    CONNECT, COPY_CELLS, KEEP, MAKE_APP, MAKE_SKILL, RETRY, SAVE, SEE_BUILD, SHOW_CHANGES, SIGN_IN,
    STEPS, UNDO, build_of,
};
use crate::ui::at_work::place_of;
use crate::ui::card::short;
use crate::ui::on_copy;
use crate::ui::view_state::ViewState;

/// The skill that writes skills, as the start of a request.
pub const MAKE_A_SKILL: &str = "/make-a-skill";
/// The steps of a request with more than this are worth a look.
const MANY_STEPS: usize = 4;
/// An answer with more lines than this is worth keeping.
const LONG_ANSWER: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The place and the request, when it is not from the conversation that goes on below it.
    pub about: Option<String>,
    pub text: String,
    /// The agent still writes it.
    pub is_growing: bool,
    pub failed: bool,
    pub buttons: Vec<UiNode>,
    /// Only for an answer with more than a few lines.
    pub save: UiNode,
}

impl Answer {
    pub fn buttons(&self, lines: usize) -> Vec<UiNode> {
        let save =
            (lines > LONG_ANSWER && !self.failed && !self.is_growing).then(|| self.save.clone());
        self.buttons.iter().cloned().chain(save).collect()
    }
}

/// What the agent wrote so far.
pub fn growing_answer(run: &Run) -> Option<Answer> {
    let is_growing = run.outcome == Outcome::Working && !run.reply.is_empty();
    let save = UiNode::button(SAVE, tr("Save as note"), ButtonKind::Normal);
    let text = run.reply.trim_end().into();
    is_growing.then(|| Answer {
        about: None,
        text,
        is_growing,
        failed: false,
        buttons: Vec::new(),
        save,
    })
}

/// For a run that changed an installed app. After a click on it, it says that the change is kept.
fn keep_button(run: &Run) -> Option<UiNode> {
    if !run.can_keep && !run.is_kept {
        return None;
    }
    let label = if run.is_kept { tr("Changes kept") } else { tr("Keep") };
    let mut button = UiNode::button(KEEP, label, ButtonKind::Normal);
    if let UiNode::Button { disabled, .. } = &mut button {
        *disabled = run.is_kept;
    }
    Some(button)
}

/// The agent couldn't go on without a service. The name on it is one that SalmOS knows, or the person's own.
fn connect_button(needs: &NeededService) -> UiNode {
    let name = [("name", &needs.name as &dyn std::fmt::Display)];
    let with_id = |id: &str| format!("{id}:{}", needs.service);
    let (id, label) = match needs.state {
        NeededState::NotConnected => (with_id(CONNECT), tr_with("Connect {name}", &name)),
        NeededState::SignInAgain => (with_id(SIGN_IN), tr_with("Sign in at {name}", &name)),
        NeededState::Works => (RETRY.into(), tr("Try again").into()),
    };
    UiNode::button(&id, &label, ButtonKind::Primary)
}

/// `None` while the agent still works on it.
pub fn answer(run: &Run, desktop: &Desktop, view: &ViewState, about: &str) -> Option<Answer> {
    let (text, failed) = match &run.outcome {
        Outcome::Waiting | Outcome::Working => return None,
        Outcome::Failed(problem) => (problem.clone(), true),
        Outcome::Stopped if run.reply.is_empty() => (tr("Stopped.").into(), false),
        Outcome::Stopped | Outcome::Done => (run.said(), false),
    };
    let mut buttons = Vec::new();
    if build_of(run).is_some() {
        buttons.push(UiNode::button(SEE_BUILD, tr("See the app"), ButtonKind::Normal));
    } else if failed && run.needs.is_none() {
        buttons.push(UiNode::button(RETRY, tr("Try again"), ButtonKind::Normal));
    }
    // Only the person at this computer connects something.
    if view.agent_box.can_search {
        buttons.extend(run.needs.as_ref().map(connect_button));
    }
    if run.changed.is_some() && run.can_undo {
        buttons.push(UiNode::button(SHOW_CHANGES, tr("Show changes"), ButtonKind::Normal));
    }
    // The corner of the selection was dragged, and that copies in every other spreadsheet.
    let is_dragged = run.fill.as_ref().is_some_and(|fill| fill.from.is_some());
    if is_dragged && run.can_undo && view.agent_box.can_search {
        let label = tr("Copy the cells instead");
        buttons.push(UiNode::button(COPY_CELLS, label, ButtonKind::Normal));
    }
    if run.can_undo {
        buttons.push(UiNode::button(UNDO, tr("Undo"), ButtonKind::Normal));
    }
    // What stays is up to the person, and not to a guest.
    if view.agent_box.can_search {
        buttons.extend(keep_button(run));
    }
    let on_copy = on_copy::line(run, desktop);
    // Only the person at this computer decides about a copy.
    if view.agent_box.can_search {
        buttons.extend(on_copy::buttons(run, desktop));
    }
    let has_helpers = desktop.agent.runs.iter().any(|it| it.parent.as_ref() == Some(&run.id));
    // The page with the copy has a button for them.
    if on_copy.is_none() && (has_helpers || run.steps.len() > MANY_STEPS) {
        buttons.push(UiNode::button(STEPS, tr("Steps"), ButtonKind::Normal));
    }
    if run.build.is_some() {
        buttons.push(UiNode::button(SEE_BUILD, tr("See the app"), ButtonKind::Normal));
    } else if run.can_be_app() && view.agent_box.can_search && on_copy.is_none() {
        // Not on a guest's screen: the app gets copies of the person's files.
        buttons.push(UiNode::button(MAKE_APP, tr("Make an app"), ButtonKind::Normal));
        // Of a skill it made, it would only make the same one again.
        if !run.request.starts_with(MAKE_A_SKILL) {
            buttons.push(UiNode::button(MAKE_SKILL, tr("Make a skill"), ButtonKind::Normal));
        }
    }
    let save = UiNode::button(SAVE, tr("Save as note"), ButtonKind::Normal);
    let about = (run.conversation != about)
        .then(|| format!("{}: “{}”", place_of(run, desktop), short(&run.request)));
    let text = [Some(text.trim_end().to_string()), on_copy];
    let text = text.into_iter().flatten().collect::<Vec<_>>().join("\n\n");
    Some(Answer { about, text, is_growing: false, failed, buttons, save })
}

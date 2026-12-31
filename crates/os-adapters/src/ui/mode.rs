//! The mode in the agent box: how much the agent may do without a question in the conversation
//! that the box is about. A click on it shows the choice, and YOLO needs a warning first.

use os_core::{
    ButtonKind, Conversation, Desktop, IconName, Mode, TextStyle, UiNode, tr, tr_with, yolo_warning,
};

use super::agent_box::conversation_id;
use super::card::Card;
use super::on_copy::copy_rows;
use super::view_state::{DESKTOP, ViewState};
use super::with_other;

/// The mode of the conversation, which opens the choice. With a name after it, such as
/// `box.mode:auto`, it is a row of the choice.
pub const MODE: &str = "box.mode";
pub const BOX_START_YOLO: &str = "box.start_yolo";
pub const BOX_NO_YOLO: &str = "box.no_yolo";
/// Takes back what the agent did since YOLO began.
pub const BOX_UNDO_YOLO: &str = "box.undo_yolo";

/// The person changes the mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Choosing {
    /// Of this conversation. When the box is about another one, the choice is over.
    pub conversation: String,
    /// They want YOLO, and read what that means.
    pub is_warned: bool,
}

fn conversation<'d>(desktop: &'d Desktop, id: &str) -> Option<&'d Conversation> {
    desktop.agent.conversations.iter().find(|it| it.id == id)
}

/// `None` when the modes can't be changed, because the OS doesn't list the conversation with the
/// desktop. A conversation that did not begin yet is in [`Mode::Ask`].
pub fn mode(desktop: &Desktop, view: &ViewState) -> Option<Mode> {
    conversation(desktop, DESKTOP)?;
    let id = conversation_id(desktop, view);
    Some(conversation(desktop, id).map_or(Mode::default(), |it| it.mode))
}

/// Whether the agent does everything without asking, in any conversation.
pub fn is_yolo(desktop: &Desktop) -> bool {
    desktop.agent.conversations.iter().any(|it| it.mode == Mode::Yolo)
}

/// The button with the mode.
pub fn mode_button(mode: Mode, is_choosing: bool) -> UiNode {
    let mut button = UiNode::button(MODE, tr(mode.name()), ButtonKind::Normal);
    if let UiNode::Button { tip, active, .. } = &mut button {
        *tip = tr("How much the agent does without asking").into();
        *active = is_choosing;
    }
    button
}

/// One row for each mode, two for work on a copy, one for each agent of
/// others, and one to take back what the agent did in YOLO. That
/// is still possible when YOLO is over.
pub fn mode_rows(
    now: Mode,
    desktop: &Desktop,
    view: &ViewState,
    choosing: &Choosing,
) -> Vec<UiNode> {
    let row = |id: &str, label: &str, icon, chosen| {
        let mut row = UiNode::button(id, label, ButtonKind::Normal);
        if let UiNode::Button { icon: shown, active, .. } = &mut row {
            (*shown, *active) = (Some(icon), chosen);
        }
        row
    };
    let mode_row = |mode: Mode| row(&row_id(mode), tr(mode.name()), icon_of(mode), mode == now);
    let mut rows: Vec<UiNode> = Mode::ALL.map(mode_row).into();
    rows.extend(copy_rows(view, &choosing.conversation));
    rows.extend(with_other::rows(desktop, view, &choosing.conversation));
    if conversation(desktop, &choosing.conversation).is_some_and(|it| it.can_undo_yolo) {
        let label = tr("Undo everything since YOLO began");
        rows.push(row(BOX_UNDO_YOLO, label, IconName::Undo, false));
    }
    rows
}

/// The mode of a row of the choice.
pub fn mode_of_row(id: &str) -> Option<Mode> {
    Mode::ALL.into_iter().find(|mode| row_id(*mode) == id)
}

fn row_id(mode: Mode) -> String {
    format!("{MODE}:{}", mode.name().to_lowercase())
}

fn icon_of(mode: Mode) -> IconName {
    match mode {
        Mode::Ask => IconName::Lock,
        Mode::Auto => IconName::Check,
        Mode::Yolo => IconName::Warning,
    }
}

/// What the person reads before YOLO begins.
pub fn warning(now: Mode, desktop: &Desktop, conversation: &str) -> Card {
    let sentences = yolo_warning(desktop.agent.confined)
        .map(|sentence| (sentence.to_string(), TextStyle::Normal));
    Card {
        sign: IconName::Warning,
        about: conversation.into(),
        title: tr("Let the agent do everything without asking?").into(),
        sentences: sentences.into(),
        answers: vec![
            UiNode::button(
                BOX_NO_YOLO,
                &tr_with("Stay in {mode}", &[("mode", &tr(now.name()))]),
                ButtonKind::Primary,
            ),
            UiNode::button(BOX_START_YOLO, tr("Start YOLO"), ButtonKind::Normal),
        ],
        detail: String::new(),
        diff: Vec::new(),
        stop: None,
    }
}

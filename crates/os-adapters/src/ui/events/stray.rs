//! Keys that are not aimed at a widget: they still do what the front window is for. A letter goes
//! to the empty input or presses the button with that letter, Enter presses the main button, and
//! Escape leaves a dialog.

use os_core::{ButtonKind, Interaction, Message, UiNode};
use serde_json::json;

use super::{Controller, Scene, find, message, os_message};
use crate::ui::view_state::WidgetKey;

/// The button that Escape presses in a dialog.
const CANCEL: &str = "cancel";
/// The id of the button that Backspace presses, such as the one of a calculator.
const BACK: &str = "back";

impl Controller {
    /// A letter, when no text has the keyboard. A document, the terminal or the first empty input takes it. In a window
    /// without inputs, such as a calculator, it presses the button with this label.
    pub(super) fn stray_text(&mut self, text: &str, scene: Scene) -> Vec<Message> {
        let Some(front) = find::front_window(scene.desktop) else { return Vec::new() };
        let id = front.id().unwrap_or_default();
        if let Some(document) = find::document(front) {
            self.focus_on(WidgetKey::new(id, document));
            return self.text_for_document(text, scene).unwrap_or_default();
        }
        let empty = || find::input_where(front, &|value, _| value.is_empty());
        if let Some(input) =
            find::terminal(front).or_else(|| find::conversation_line(front)).or_else(empty)
        {
            self.focus_on(WidgetKey::new(id, input));
            return self.insert_text(text, scene).unwrap_or_default();
        }
        if find::input_where(front, &|_, _| true).is_some() {
            return Vec::new();
        }
        let is_key = |label: &str| label.eq_ignore_ascii_case(text) || label == printed(text);
        let Some(button) = button_where(front, &|label, _| is_key(label.trim())) else {
            return Vec::new();
        };
        // Enter now means the main button, and not the one that the mouse pressed before.
        self.view.focus = None;
        vec![message(scene.desktop, &WidgetKey::new(id, button), Interaction::Click)]
    }

    /// Backspace, when no text has the keyboard.
    pub(super) fn press_back(&self, scene: Scene) -> Option<Message> {
        let front = find::front_window(scene.desktop)?;
        let back = WidgetKey::new(front.id()?, BACK);
        let has_input = find::input_where(front, &|_, _| true).is_some();
        let node = find::node(scene.desktop, &back);
        let can_press = !has_input && matches!(node, Some(UiNode::Button { disabled: false, .. }));
        can_press.then(|| message(scene.desktop, &back, Interaction::Click))
    }

    pub(super) fn press_main_button(&self, scene: Scene) -> Option<Message> {
        let front = find::front_window(scene.desktop)?;
        let button = button_where(front, &|_, kind| kind == ButtonKind::Primary)?;
        let key = WidgetKey::new(front.id()?, button);
        Some(message(scene.desktop, &key, Interaction::Click))
    }

    /// `None` when the front window is no dialog, and the person doesn't write a new name there either.
    pub(super) fn leave_dialog(&self, scene: Scene) -> Option<Message> {
        let front = find::front_window(scene.desktop)?;
        let UiNode::Window { id, modal, .. } = front else { return None };
        let names = self.view.focus.as_ref().filter(|key| key.window == *id);
        let names = names.is_some_and(|key| find::selects_all(scene.desktop, key));
        if !modal && !names {
            return None;
        }
        let cancel = WidgetKey::new(id, CANCEL);
        let can_cancel = matches!(
            find::node(scene.desktop, &cancel),
            Some(UiNode::Button { disabled: false, .. })
        );
        if can_cancel {
            return Some(message(scene.desktop, &cancel, Interaction::Click));
        }
        modal.then(|| os_message(id, "os.close", json!({})))
    }
}

/// The sign on a button for one that a keyboard has.
fn printed(text: &str) -> &str {
    match text {
        "*" => "×",
        "/" => "÷",
        "-" => "−",
        text => text,
    }
}

/// The first button that can be pressed and whose label and kind are right.
fn button_where<'n>(
    node: &'n UiNode,
    is_right: &dyn Fn(&str, ButtonKind) -> bool,
) -> Option<&'n str> {
    match node {
        UiNode::Button { id, label, kind, disabled: false, .. } if is_right(label, *kind) => {
            Some(id)
        }
        _ => node.children().into_iter().find_map(|child| button_where(child, is_right)),
    }
}

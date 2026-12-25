//! Short ways to write the widgets and commands that the built-in apps use.

use os_core::{ButtonKind, Command, TextStyle, UiNode};
use serde_json::Value;

pub fn window(title: impl Into<String>, w: i32, h: i32, children: Vec<UiNode>) -> UiNode {
    let (id, title) = (String::new(), title.into());
    UiNode::Window { id, title, x: 0, y: 0, w, h, modal: false, flush: false, children }
}

/// A window from edge to edge, without space around its content.
pub fn page(title: &str, w: i32, h: i32, children: Vec<UiNode>) -> UiNode {
    let mut page = window(title, w, h, children);
    if let UiNode::Window { flush, .. } = &mut page {
        *flush = true;
    }
    page
}

pub fn row(children: Vec<UiNode>) -> UiNode {
    UiNode::Row { gap: None, children }
}

pub fn column(children: Vec<UiNode>) -> UiNode {
    UiNode::Column { gap: None, children }
}

pub fn split(ratio: f32, left: UiNode, right: UiNode) -> UiNode {
    UiNode::SplitPane { ratio, left: Box::new(left), right: Box::new(right) }
}

pub fn scroll(id: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Scroll { id: id.into(), follow: false, children }
}

/// Shows its end first, for output that grows.
pub fn log(id: &str, children: Vec<UiNode>) -> UiNode {
    UiNode::Scroll { id: id.into(), follow: true, children }
}

pub fn tabs(labels: &[&str], selected_index: usize, children: Vec<UiNode>) -> UiNode {
    let labels = labels.iter().map(|label| label.to_string()).collect();
    UiNode::Tabs { id: "tab".into(), labels, selected_index, children }
}

pub fn text(content: impl Into<String>, style: TextStyle) -> UiNode {
    UiNode::text(content, style)
}

pub fn dim(content: impl Into<String>) -> UiNode {
    text(content, TextStyle::Dim)
}

pub fn input(id: &str, value: &str, placeholder: &str) -> UiNode {
    UiNode::input(id, value, placeholder)
}

pub fn button(id: &str, label: &str, enabled: bool) -> UiNode {
    let mut button = UiNode::button(id, label, ButtonKind::Normal);
    if let UiNode::Button { disabled, .. } = &mut button {
        *disabled = !enabled;
    }
    button
}

/// The button that Enter would press.
pub fn main_button(id: &str, label: &str, enabled: bool) -> UiNode {
    let mut button = button(id, label, enabled);
    if let UiNode::Button { kind, .. } = &mut button {
        *kind = ButtonKind::Primary;
    }
    button
}

/// A message to this window. `os.` messages control the desktop.
pub fn send(msg_type: &str, payload: Value) -> Command {
    Command::Send { window_id: None, msg_type: msg_type.into(), payload }
}

pub fn send_to(window_id: &str, msg_type: &str, payload: Value) -> Command {
    Command::Send { window_id: Some(window_id.into()), msg_type: msg_type.into(), payload }
}

/// At most `max` characters of a text.
pub fn shorten(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some(_) => text.chars().take(max.saturating_sub(1)).chain(['…']).collect(),
        None => text.into(),
    }
}

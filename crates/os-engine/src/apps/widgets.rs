//! Short ways to write the widgets and commands that the built-in apps use.

use os_core::{ButtonKind, Command, TextStyle, UiNode};
use serde_json::Value;

pub fn window(title: impl Into<String>, w: i32, h: i32, children: Vec<UiNode>) -> UiNode {
    let (id, title) = (String::new(), title.into());
    UiNode::Window { id, title, x: 0, y: 0, w, h, modal: false, children }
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
    UiNode::Text { content: content.into(), style }
}

pub fn dim(content: impl Into<String>) -> UiNode {
    text(content, TextStyle::Dim)
}

pub fn input(id: &str, value: &str, placeholder: &str) -> UiNode {
    let (value, placeholder) = (value.into(), placeholder.into());
    UiNode::Input { id: id.into(), value, placeholder, rows: 1 }
}

pub fn button(id: &str, label: &str, enabled: bool) -> UiNode {
    any_button(id, label, ButtonKind::Normal, enabled)
}

/// The button that Enter would press.
pub fn main_button(id: &str, label: &str, enabled: bool) -> UiNode {
    any_button(id, label, ButtonKind::Primary, enabled)
}

fn any_button(id: &str, label: &str, kind: ButtonKind, enabled: bool) -> UiNode {
    UiNode::Button { id: id.into(), label: label.into(), kind, disabled: !enabled }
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

//! The page of the settings that says what SalmOS is.

use os_core::{IconName, TextStyle, UiNode};

use crate::apps::widgets::{column, dim, row, text};

const WHAT_IT_IS: &str = "A desktop where every window is live data. You see widgets, and AI \
                          agents read and use the same ones. Press Ctrl+K and tell the agent \
                          what to change, in any window.";
const KEYS: [(&str, &str); 6] = [
    ("Ctrl+K", "Find something, or ask the agent"),
    ("Tab", "Accept a suggestion"),
    ("Ctrl+Z", "Undo anything"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+W", "Close the window"),
    ("F6, Ctrl+Tab", "Next window"),
];

pub fn view() -> Vec<UiNode> {
    let logo = UiNode::Icon { id: "logo".into(), name: IconName::Agent, label: String::new() };
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let mut children = vec![
        row(vec![logo, column(vec![text("SalmOS", TextStyle::Heading), dim(version)])]),
        text(WHAT_IT_IS, TextStyle::Normal),
    ];
    children.push(UiNode::Table {
        icons: Vec::new(),
        id: "keys".into(),
        headers: vec!["Keys".into(), "What they do".into()],
        rows: KEYS.map(|(keys, action)| vec![keys.into(), action.into()]).to_vec(),
        selected_index: None,
    });
    children
}

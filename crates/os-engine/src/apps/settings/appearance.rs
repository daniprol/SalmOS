//! The page of the settings where the person chooses a theme.

use os_core::{SystemInfo, UiNode};

/// A picture of every theme. A click on one changes the desktop at once.
pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let preview = |(id, name): &(String, String)| UiNode::Preview {
        id: format!("theme:{id}"),
        theme: id.clone(),
        label: name.clone(),
        selected: *id == system.theme,
    };
    let children = system.themes.iter().map(preview).collect();
    vec![UiNode::Grid { cols: 3, gap: None, children }]
}

//! The page of the settings where the person chooses a theme.

use os_core::{SystemInfo, UiNode};

use crate::apps::widgets::{button, row};

/// Opens the page of the app drawer where the person adds something from a file or a link.
pub const ADD: &str = "add_theme";

/// A picture of every theme. A click on one changes the desktop at once.
pub fn view(system: &SystemInfo) -> Vec<UiNode> {
    let preview = |(id, name): &(String, String)| UiNode::Preview {
        id: format!("theme:{id}"),
        theme: id.clone(),
        label: name.clone(),
        selected: *id == system.theme,
    };
    let children = system.themes.iter().map(preview).collect();
    let mut buttons = vec![button(ADD, "Add a theme from a link or file", true)];
    let is_added =
        |(id, _): &&(String, String)| *id == system.theme && system.added_themes.contains(id);
    if let Some((id, name)) = system.themes.iter().find(is_added) {
        buttons.push(button(&format!("os.remove_theme:{id}"), &format!("Remove {name}"), true));
    }
    vec![UiNode::Grid { cols: 3, gap: None, children }, row(buttons)]
}

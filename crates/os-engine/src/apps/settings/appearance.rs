//! The page of the settings where the person chooses a theme and a language.

use os_core::{Command, Language, SystemInfo, UiNode, tr, tr_with};
use serde_json::json;

use crate::apps::widgets::{button, change_setting, row, section};

/// The message of the list of languages.
pub const LANGUAGE: &str = "language";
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
    let mut buttons = vec![button(ADD, tr("Add a theme from a link or file"), true)];
    let is_added =
        |(id, _): &&(String, String)| *id == system.theme && system.added_themes.contains(id);
    if let Some((id, name)) = system.themes.iter().find(is_added) {
        buttons.push(button(
            &format!("os.remove_theme:{id}"),
            &tr_with("Remove {name}", &[("name", &name)]),
            true,
        ));
    }
    vec![
        section(tr("Language"), vec![language(system)]),
        section(
            tr("Theme"),
            vec![UiNode::Grid { cols: 3, gap: None, children, least: None }, row(buttons)],
        ),
    ]
}

/// The language of the computer comes first, and then all of them by their own names.
fn language(system: &SystemInfo) -> UiNode {
    let computer = tr_with(
        "Like the computer ({language})",
        &[("language", &system.computer_language.name())],
    );
    let names = Language::ALL.iter().map(|language| language.name().to_string());
    let chosen = |language| Language::ALL.iter().position(|it| *it == language);
    UiNode::Select {
        id: LANGUAGE.into(),
        options: [computer].into_iter().chain(names).collect(),
        selected_index: system.settings.language.and_then(chosen).map_or(0, |place| place + 1),
    }
}

/// The person chose a language from the list.
pub fn change_language(index: usize) -> Command {
    let language = index.checked_sub(1).and_then(|place| Language::ALL.get(place));
    change_setting("language", json!(language))
}

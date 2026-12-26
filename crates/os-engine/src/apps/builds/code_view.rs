//! How the code of a build looks: the files at the left, and one of them or everything that is new.

use os_core::{Build, ButtonKind, DiffLine, IconName, TextStyle, UiNode};

use super::code::{Code, CodeText};
use super::view::{count, title};
use crate::apps::app_words::shown_code;
use crate::apps::widgets::{dim, icon_list, scroll, split, text};

pub fn code_tools(build: &Build, code: &Code) -> Vec<UiNode> {
    let mut children = vec![
        UiNode::icon_button("back", IconName::Back, "Back to the app", true),
        text(format!("The code of {}", title(build)), TextStyle::Normal),
    ];
    if code.text.as_ref().is_some_and(|text| text.version != build.version) {
        children.push(UiNode::button("reload", "Show the new version", ButtonKind::Primary));
    }
    children
}

pub fn code_page(build: &Build, code: &Code) -> UiNode {
    let Some(text) = &code.text else { return dim("Looking at the code…") };
    let everything = if build.replaces.is_some() { "What is new" } else { "The whole app" };
    let names = text.files.iter().map(|file| (IconName::File, file.name.clone()));
    let rows = [(IconName::Apps, everything.into())].into_iter().chain(names);
    let shown = code.shown();
    let row = text.files.iter().position(|file| shown.is_some_and(|it| it.name == file.name));
    let content = match shown {
        Some(file) => code_text(file.text.as_str()),
        None => UiNode::Diff { lines: all_lines(text) },
    };
    // The place where one stopped to read belongs to the file.
    let id = format!("code:{}", shown.map_or("", |file| &file.name));
    let list = icon_list("file", rows, Some(row.map_or(0, |row| row + 1)));
    split(0.25, list, scroll(&id, vec![content]))
}

fn code_text(code: &str) -> UiNode {
    text(shown_code(code), TextStyle::Mono)
}

fn all_lines(text: &CodeText) -> Vec<DiffLine> {
    let shown = |line: &DiffLine| DiffLine { text: shown_code(&line.text), ..line.clone() };
    text.lines.iter().map(shown).collect()
}

pub fn code_status(code: &Code) -> String {
    match (&code.text, code.shown()) {
        (None, _) => String::new(),
        (Some(text), Some(file)) => {
            format!("Version {}, {}", text.version, count(file.text.lines().count(), "line"))
        }
        (Some(text), None) => format!("Version {}, all parts together", text.version),
    }
}

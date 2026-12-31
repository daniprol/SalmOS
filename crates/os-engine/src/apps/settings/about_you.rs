//! The page of the settings that the person writes for the agent. It reads the page with each request, and can't
//! write here.

use os_core::{ButtonKind, Command, Message, Settings, SystemInfo, TextStyle, UiNode, tr, tr_with};
use serde_json::json;

use crate::apps::widgets::{change_setting, dim, row, spaced, text};

const ROWS: u16 = 14;

/// `draft` is what is not saved yet.
pub fn update(draft: &mut Option<String>, msg: &Message) -> Vec<Command> {
    // Otherwise the person could save words that somebody else put there.
    if !msg.actor.is_owner() {
        return Vec::new();
    }
    match msg.msg_type.as_str() {
        "about_you" => *draft = msg.text("value").map(String::from),
        "save" if !draft.as_deref().is_some_and(Settings::is_too_much_about_you) => {
            let words = draft.take();
            return words.map(|it| change_setting("about_you", json!(it))).into_iter().collect();
        }
        _ => {}
    }
    Vec::new()
}

pub fn view(draft: Option<&str>, system: &SystemInfo) -> Vec<UiNode> {
    let saved = system.settings.about_you.as_str();
    let now = draft.unwrap_or(saved);
    let mut page = UiNode::input(
        "about_you",
        now,
        tr("Such as: I am Ana, I have a bakery. Short letters, please."),
    );
    if let UiNode::Input { rows, .. } = &mut page {
        *rows = ROWS;
    }
    let is_new = now != saved;
    let is_too_long = Settings::is_too_much_about_you(now);
    let mut save = UiNode::button("save", tr("Save"), ButtonKind::Primary);
    if let UiNode::Button { disabled, .. } = &mut save {
        *disabled = !is_new || is_too_long;
    }
    let state = if is_too_long {
        let count = [
            ("count", &now.chars().count() as &dyn std::fmt::Display),
            ("most", &Settings::MAX_ABOUT_YOU),
        ];
        text(tr_with("{count} letters. It can have {most}", &count), TextStyle::Error)
    } else if is_new {
        dim(tr("Not saved yet"))
    } else if saved.is_empty() {
        dim(tr("Nothing here yet"))
    } else {
        dim(tr("Saved. Your agent reads it from the next request on"))
    };
    let parts = vec![
        text(
            tr(
                "What should your agent always know? Who you are, whom you work with, how you like things done.",
            ),
            TextStyle::Normal,
        ),
        page,
        row(vec![save, state]),
        dim(tr(
            "It goes to the company of your model with each request, so write no passwords. Only you write here, never the agent. Requests of guests go without it.",
        )),
    ];
    vec![spaced(14, parts)]
}

//! The page of somebody whom the person knows.

use os_core::{Card, Command, Message, SystemInfo, TextStyle, UiNode, tr};
use serde::Serialize;

use crate::apps::widgets::{column, dim, row, text};

#[derive(Default, Serialize)]
pub struct Model {}

impl Model {
    pub fn update(&mut self, _msg: &Message, _system: &SystemInfo) -> Vec<Command> {
        Vec::new()
    }

    /// `key` is that of their card.
    pub fn view(&self, key: &str, system: &SystemInfo) -> Vec<UiNode> {
        let Some(contact) = system.circle.contact(key) else {
            return vec![dim(tr("Nobody yet."))];
        };
        card(&contact.card)
    }
}

/// Who somebody is, on top of a page.
pub fn card(card: &Card) -> Vec<UiNode> {
    let name = column(vec![text(&card.name, TextStyle::Heading), dim(format!("@{}", card.handle))]);
    vec![row(vec![name]), dim(&card.about)]
}

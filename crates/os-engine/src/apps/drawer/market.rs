//! What the drawer does with the marketplace: it opens the pages Discover and Publish, and gives them their
//! messages.

use os_core::{Actor, Command, MarketAction, Message};
use serde_json::json;

use super::choosing::{Item, Shelf};
use super::discover::LOOK;
use super::importing::Chosen;
use super::publish::Publish;
use super::{Drawer, is_address};
use crate::apps::widgets::send;

/// What the OS says to the page Publish.
const ANSWERS: [&str; 5] =
    ["file_written", "file_read", "package_read", "app_published", "effect_failed"];

impl Drawer {
    /// Whether there is a marketplace.
    pub fn has_market(&self) -> bool {
        !self.system.settings.online.server.trim().is_empty()
    }

    /// `None` when the message is about something else.
    pub fn use_market(&mut self, msg: &Message) -> Option<Vec<Command>> {
        if self.model.importing.is_none()
            && let Some(page) = &mut self.model.publishing
        {
            if msg.msg_type == "back" {
                self.model.publishing = None;
                return Some(Vec::new());
            }
            if msg.actor == Actor::System && ANSWERS.contains(&&*msg.msg_type)
                || msg.msg_type.starts_with("publish_")
            {
                return Some(page.change(msg));
            }
            return None;
        }
        let is_there = self.shelf() == Shelf::Discover && self.model.importing.is_none();
        match msg.msg_type.as_str() {
            "publish" if self.has_market() && msg.actor.is_owner() => {
                let page = match self.selected() {
                    Some(Item::App(app)) => Some(Publish::new(app)),
                    _ => None,
                };
                self.model.publishing = page;
                Some(vec![send("os.github", json!({ "step": "look" }))])
            }
            "find" if is_there && msg.payload.get("submit").is_some() => {
                let words = msg.text("value").unwrap_or_default();
                (!is_address(words)).then(|| self.model.discover.find(words))
            }
            LOOK if msg.actor.is_owner() => {
                let repo = msg.text("arg").unwrap_or_default().to_string();
                let commands = self.model.look_at(&repo);
                self.model.discover.chosen = Some(repo);
                Some(commands)
            }
            "get" => {
                let count = self.count_use();
                let mut commands = self.model.import(msg);
                let is_kept = !commands.is_empty();
                commands.extend(count.filter(|_| is_kept));
                Some(commands)
            }
            "kind" | "order" | "again" | "apps_found" => {
                Some(self.model.discover.change(msg, &self.system.settings.online.server))
            }
            _ => None,
        }
    }

    /// Tells the server that somebody uses an app from Discover. It doesn't learn who.
    fn count_use(&self) -> Option<Command> {
        let repo = self.model.discover.chosen.clone()?;
        let shown = self.model.importing.as_ref()?.chosen.as_ref()?;
        let action = MarketAction::Got { repo: repo.clone() };
        (*shown == Chosen::Link(repo)).then_some(Command::Market { action })
    }
}

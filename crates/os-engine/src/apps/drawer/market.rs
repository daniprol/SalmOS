//! What the drawer does with Agora, the marketplace: it opens the pages Agora and Publish, and gives them their
//! messages.

use os_core::{Actor, Command, MarketAction, Message, SavedApp};
use serde_json::json;

use super::agora::LOOK;
use super::choosing::{Item, Shelf};
use super::importing::Chosen;
use super::publish::Publish;
use super::{Drawer, is_address};
use crate::apps::widgets::send;

/// What the OS says to the page Publish.
const ANSWERS: [&str; 5] =
    ["file_written", "file_read", "package_read", "app_published", "effect_failed"];

impl Drawer {
    /// Whether there is a server with Agora.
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
        let is_there = self.shelf() == Shelf::Agora && self.model.importing.is_none();
        match msg.msg_type.as_str() {
            "publish" if self.has_market() && msg.actor.is_owner() => {
                let page = match (self.shelf(), self.selected()) {
                    (Shelf::Skills, _) => self.chosen_skill().map(Publish::of_skill),
                    (_, Some(Item::App(app))) => Some(Publish::new(app)),
                    _ => None,
                };
                self.model.publishing = page;
                Some(vec![send("os.github", json!({ "step": "look" }))])
            }
            "skills_in_agora" if self.has_market() => {
                self.model.shelf = Some(Shelf::Agora);
                Some(self.model.agora.open_skills())
            }
            "find" if is_there && msg.payload.get("submit").is_some() => {
                let words = msg.text("value").unwrap_or_default();
                (!is_address(words)).then(|| self.model.agora.find(words))
            }
            LOOK if msg.actor.is_owner() => {
                let repo = msg.text("arg").unwrap_or_default().to_string();
                let commands = self.model.look_at(&repo);
                self.model.agora.chosen = Some(repo);
                Some(commands)
            }
            "get" => {
                if let Some(commands) = self.get_skill() {
                    return Some(commands);
                }
                let count = self.count_use();
                let old = self.replaced().map(|app| app.info.id.clone());
                let mut commands = self.model.import(msg);
                let is_kept = !commands.is_empty();
                // No other app is new then.
                if is_kept && old.is_some() {
                    (self.model.selected, self.model.shelf) = (old, Some(Shelf::All));
                    (self.model.expects_app, self.model.words) = (false, String::new());
                }
                commands.extend(count.filter(|_| is_kept));
                Some(commands)
            }
            "check" => Some(self.check(msg)),
            "app_checked" if msg.actor == Actor::System => Some(self.was_checked(msg)),
            "kind" | "order" | "again" | "apps_found" => {
                Some(self.model.agora.change(msg, &self.system.settings.online.server))
            }
            _ => None,
        }
    }

    /// The app that the one on the screen takes the place of, see `os.import_app`.
    pub fn replaced(&self) -> Option<&SavedApp> {
        let new = self.model.importing.as_ref()?.app.as_ref()?;
        let gives_way =
            |app: &&SavedApp| app.installed.as_ref().is_some_and(|it| it.gives_way_to(&new.source));
        self.system.saved_apps.iter().find(gives_way).filter(|_| new.package.has_manifest())
    }

    /// Tells the server that somebody uses an app from Agora. It doesn't learn who.
    pub(super) fn count_use(&self) -> Option<Command> {
        let repo = self.model.agora.chosen.clone()?;
        let shown = self.model.importing.as_ref()?.chosen.as_ref()?;
        let action = MarketAction::Got { repo: repo.clone() };
        (*shown == Chosen::Link(repo)).then_some(Command::Market { action })
    }
}

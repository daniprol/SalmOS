//! Which apps are showing, and which one is selected.

use os_core::{IconName, SavedApp, SavedSkill, WindowInfo};
use serde::Serialize;

use super::Drawer;
use crate::skills::KEY;

/// A row at the side.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shelf {
    All,
    /// What the agent knows how to do.
    Skills,
    /// Services and programs that the agent and apps can use.
    Connections,
    /// Those with a new version.
    Updates,
    /// Open windows with an app that the agent made and nobody saved.
    Unsaved,
    /// What other people published.
    Agora,
    Tag(String),
}

/// A row in the table.
pub enum Item<'a> {
    App(&'a SavedApp),
    /// Only one with a new version. All of them are on a shelf of their own.
    Skill(&'a SavedSkill),
    Window(&'a WindowInfo),
}

impl Item<'_> {
    /// For a skill it is not the id alone, because an app can have the same one.
    pub fn id(&self) -> String {
        match self {
            Item::App(app) => app.info.id.clone(),
            Item::Skill(skill) => format!("{KEY}{}", skill.id),
            Item::Window(window) => window.id.clone(),
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Item::App(app) => &app.info.title,
            Item::Skill(skill) => &skill.title,
            Item::Window(window) => &window.title,
        }
    }

    pub fn tags(&self) -> &[String] {
        match self {
            Item::App(app) => &app.tags,
            Item::Skill(_) | Item::Window(_) => &[],
        }
    }

    pub fn icon(&self) -> IconName {
        match self {
            Item::App(app) => app.info.icon,
            Item::Skill(_) => IconName::Skill,
            Item::Window(window) => window.icon,
        }
    }

    fn has(&self, words: &str) -> bool {
        let names = self.tags().iter().map(String::as_str).chain([self.title()]);
        names.into_iter().any(|name| name.to_lowercase().contains(words))
    }
}

impl Drawer {
    pub fn shelves(&self) -> Vec<Shelf> {
        let apps = self.system.saved_apps.iter();
        let mut tags: Vec<String> = apps.flat_map(|app| app.tags.clone()).collect();
        tags.sort_by_key(|tag| tag.to_lowercase());
        tags.dedup();
        let has_source =
            |app: &SavedApp| app.installed.as_ref().is_some_and(|it| it.source.address().is_some());
        let is_shared = |skill: &SavedSkill| {
            skill.source.as_ref().is_some_and(|source| source.address().is_some())
        };
        let has_updates = self.system.saved_apps.iter().any(has_source)
            || self.system.skills.iter().any(is_shared);
        let updates = has_updates.then_some(Shelf::Updates);
        let agora = self.has_market().then_some(Shelf::Agora);
        // Some computers can't reach any, such as the demo in a web page.
        let connections = (!self.system.services.is_empty()).then_some(Shelf::Connections);
        let first = [Shelf::All, Shelf::Skills]
            .into_iter()
            .chain(connections)
            .chain(updates)
            .chain(agora)
            .chain([Shelf::Unsaved]);
        first.chain(tags.into_iter().map(Shelf::Tag)).collect()
    }

    /// The chosen one. When the drawer is empty, what could be saved is of more use.
    pub fn shelf(&self) -> Shelf {
        let chosen = self.model.shelf.clone().filter(|shelf| self.shelves().contains(shelf));
        chosen.unwrap_or_else(|| {
            let is_empty = self.system.saved_apps.is_empty();
            if is_empty && self.unsaved().next().is_some() { Shelf::Unsaved } else { Shelf::All }
        })
    }

    pub fn unsaved(&self) -> impl Iterator<Item = &WindowInfo> {
        self.system.windows.iter().filter(|window| window.unsaved)
    }

    /// Everything with a new version.
    pub fn updatable(&self) -> impl Iterator<Item = Item<'_>> {
        let apps = self.system.saved_apps.iter().filter(|app| !app.update.is_empty());
        let skills = self.system.skills.iter().filter(|skill| !skill.update.is_empty());
        apps.map(Item::App).chain(skills.map(Item::Skill))
    }

    pub fn shown(&self) -> Vec<Item<'_>> {
        self.items(&self.shelf())
    }

    /// What is on a shelf and has the words that the person is looking for.
    pub fn items(&self, shelf: &Shelf) -> Vec<Item<'_>> {
        let apps = self.system.saved_apps.iter();
        let items: Vec<Item> = match shelf {
            Shelf::All => apps.map(Item::App).collect(),
            Shelf::Updates => self.updatable().collect(),
            Shelf::Unsaved => self.unsaved().map(Item::Window).collect(),
            Shelf::Agora | Shelf::Skills | Shelf::Connections => Vec::new(),
            Shelf::Tag(tag) => apps.filter(|app| app.tags.contains(tag)).map(Item::App).collect(),
        };
        let words = self.model.words.trim().to_lowercase();
        items.into_iter().filter(|item| item.has(&words)).collect()
    }

    /// The one that the person chose, or the first one.
    pub fn selected(&self) -> Option<Item<'_>> {
        let mut shown = self.shown();
        let chosen = shown.iter().position(|item| self.model.selected.as_ref() == Some(&item.id()));
        (!shown.is_empty()).then(|| shown.swap_remove(chosen.unwrap_or(0)))
    }
}

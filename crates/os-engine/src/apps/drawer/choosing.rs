//! Which apps are showing, and which one is selected.

use os_core::{IconName, SavedApp, WindowInfo};
use serde::Serialize;

use super::Drawer;

/// A row at the side.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shelf {
    All,
    /// Those with a new version.
    Updates,
    /// Open windows with an app that the agent made and nobody saved.
    Unsaved,
    /// What other people published.
    Discover,
    Tag(String),
}

/// A row in the table.
pub enum Item<'a> {
    App(&'a SavedApp),
    Window(&'a WindowInfo),
}

impl Item<'_> {
    pub fn id(&self) -> &str {
        match self {
            Item::App(app) => &app.info.id,
            Item::Window(window) => &window.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Item::App(app) => &app.info.title,
            Item::Window(window) => &window.title,
        }
    }

    pub fn tags(&self) -> &[String] {
        match self {
            Item::App(app) => &app.tags,
            Item::Window(_) => &[],
        }
    }

    pub fn icon(&self) -> IconName {
        match self {
            Item::App(app) => app.info.icon,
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
        let updates = self.system.saved_apps.iter().any(has_source).then_some(Shelf::Updates);
        let discover = self.has_market().then_some(Shelf::Discover);
        let first = [Shelf::All].into_iter().chain(updates).chain(discover).chain([Shelf::Unsaved]);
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

    pub fn updatable(&self) -> impl Iterator<Item = &SavedApp> {
        self.system.saved_apps.iter().filter(|app| !app.update.is_empty())
    }

    pub fn shown(&self) -> Vec<Item<'_>> {
        let apps = self.system.saved_apps.iter();
        let items: Vec<Item> = match self.shelf() {
            Shelf::All => apps.map(Item::App).collect(),
            Shelf::Updates => self.updatable().map(Item::App).collect(),
            Shelf::Unsaved => self.unsaved().map(Item::Window).collect(),
            Shelf::Discover => Vec::new(),
            Shelf::Tag(tag) => apps.filter(|app| app.tags.contains(&tag)).map(Item::App).collect(),
        };
        let words = self.model.words.trim().to_lowercase();
        items.into_iter().filter(|item| item.has(&words)).collect()
    }

    /// The one that the person chose, or the first one.
    pub fn selected(&self) -> Option<Item<'_>> {
        let mut shown = self.shown();
        let chosen =
            shown.iter().position(|item| self.model.selected.as_deref() == Some(item.id()));
        (!shown.is_empty()).then(|| shown.swap_remove(chosen.unwrap_or(0)))
    }
}

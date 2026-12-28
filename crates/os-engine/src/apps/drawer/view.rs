//! The frame of the window: the field at the top, the shelves at the side, and the open page.

use os_core::{IconName, MenuItem, UiNode, WidgetMenu, to_translate, tr, tr_with};

use super::choosing::{Item, Shelf};
use super::{Drawer, is_address};
use crate::apps::widgets::{dim, icon_list, input, page, row, split, with_menus};
use crate::skills::is_place;

const NO_APPS: &str = to_translate("Ask the agent for an app. When you like it, save it here.");

impl Drawer {
    pub fn default_view(&self) -> UiNode {
        let toolbar = row(vec![
            UiNode::icon_button(
                "import",
                IconName::Import,
                tr("Get an app, a skill or a theme from a file"),
                true,
            ),
            input(
                "find",
                &self.model.words,
                tr("Find an app, a skill or a connection, or paste an address"),
            ),
        ]);
        let content = split(0.2, self.side(), self.page());
        let window = page(tr("App drawer"), 1000, 600, vec![toolbar, content, dim(self.status())]);
        with_menus(window, self.menus())
    }

    fn page(&self) -> UiNode {
        if let Some(importing) = &self.model.importing {
            return importing.view(self);
        }
        if let Some(publishing) = &self.model.publishing {
            return publishing.view(&self.system.circle);
        }
        if self.shelf() == Shelf::Agora {
            return self.model.agora.view();
        }
        if self.shelf() == Shelf::Connections {
            return self.connections_view();
        }
        if self.shelf() == Shelf::Skills {
            return self.skills_view();
        }
        match (self.selected(), &self.model.sharing) {
            (Some(Item::App(app)), Some(sharing)) => {
                sharing.view(app, self.has_market(), &self.system.circle)
            }
            (Some(item), _) if self.shelf() == Shelf::Updates => self.updates(&item),
            (Some(item), _) => split(0.46, self.table(&item), self.about(&item)),
            (None, _) => dim(self.why_empty()),
        }
    }

    fn side(&self) -> UiNode {
        let shelves = self.shelves();
        // Another app or theme is on none of the shelves yet. A skill came from the shelf with the ways to one.
        let shelf = match &self.model.importing {
            None => Some(self.shelf()),
            Some(importing) => importing.is_skill().then_some(Shelf::Skills),
        };
        let chosen = shelves.iter().position(|it| Some(it) == shelf.as_ref());
        let row = |shelf: &Shelf| match shelf {
            Shelf::All => (IconName::Apps, tr("Your apps").into()),
            Shelf::Skills => (IconName::Skill, tr("Skills").into()),
            Shelf::Connections => (IconName::Link, tr("Connections").into()),
            Shelf::Updates => (IconName::Reload, tr("Updates").into()),
            Shelf::Agora => (IconName::Store, tr("Agora").into()),
            Shelf::Unsaved => (IconName::Agent, tr("Not saved").into()),
            Shelf::Tag(tag) => (IconName::Tag, tag.clone()),
        };
        let mut list = icon_list("shelf", shelves.iter().map(row), chosen);
        if let UiNode::List { notes, .. } = &mut list {
            *notes = shelves.iter().map(|shelf| self.note(shelf)).collect();
        }
        list
    }

    /// How many things are on a shelf that need the person. While they look for something, how many fit.
    fn note(&self, shelf: &Shelf) -> String {
        let is_searching = !self.model.words.trim().is_empty();
        let count = match shelf {
            // What is there is only known after Enter.
            Shelf::Agora => 0,
            Shelf::Connections if is_searching => self.count_connections(),
            Shelf::Connections if self.some_need_person() => return "!".into(),
            Shelf::Connections => 0,
            Shelf::Skills if is_searching => self.skills().len(),
            Shelf::Skills => 0,
            Shelf::Unsaved | Shelf::Updates => self.items(shelf).len(),
            Shelf::All | Shelf::Tag(_) if is_searching => self.items(shelf).len(),
            Shelf::All | Shelf::Tag(_) => 0,
        };
        if count == 0 { String::new() } else { count.to_string() }
    }

    fn menus(&self) -> Vec<WidgetMenu> {
        if self.shelf() == Shelf::Connections {
            return self.tool_menus();
        }
        let items = match self.selected() {
            Some(Item::App(_)) => vec![
                MenuItem::new("open", tr("Open"), IconName::Play).keys("enter"),
                MenuItem::line(),
                MenuItem::new("pin", tr("Add to the desktop"), IconName::Pin),
                MenuItem::new("share", tr("Share it"), IconName::Share),
                MenuItem::new("remove", tr("Remove"), IconName::Trash).keys("delete backspace"),
            ],
            Some(Item::Window(_)) => vec![
                MenuItem::new("show", tr("Show"), IconName::Play).keys("enter"),
                MenuItem::new("save", tr("Save"), IconName::Save),
            ],
            Some(Item::Skill(_)) | None => return self.skill_menu().into_iter().collect(),
        };
        vec![WidgetMenu::new("pick", items)]
    }

    fn why_empty(&self) -> &'static str {
        match self.shelf() {
            _ if is_address(&self.model.words) || is_place(&self.model.words) => {
                tr("Press Enter to look at it")
            }
            _ if !self.model.words.trim().is_empty() => tr("No app has this name"),
            Shelf::Updates => tr("Everything is up to date"),
            Shelf::Unsaved => tr("Every open app of the agent is saved"),
            _ => tr(NO_APPS),
        }
    }

    fn status(&self) -> String {
        if !self.model.news.is_empty() {
            return self.model.news.clone();
        }
        if let Some(importing) = &self.model.importing {
            return importing.status(self).into();
        }
        if let Some(publishing) = &self.model.publishing {
            return publishing.status();
        }
        if self.shelf() == Shelf::Agora {
            return self.model.agora.status();
        }
        if self.shelf() == Shelf::Connections {
            return self.about_connections();
        }
        if self.shelf() == Shelf::Skills {
            return self.skills_status();
        }
        if self.model.sharing.is_some() {
            return tr("The app keeps running here as before").into();
        }
        if self.model.new_tags.is_some() {
            return tr("Enter keeps the tags").into();
        }
        if self.shelf() == Shelf::Updates {
            return tr("Nothing updates itself. SalmOS looks for new versions once a day").into();
        }
        match self.system.saved_apps.len() {
            1 => tr("1 app").into(),
            count => tr_with("{count} apps", &[("count", &count)]),
        }
    }
}

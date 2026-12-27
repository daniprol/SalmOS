//! What the window shows.

use os_core::{
    ButtonKind, IconName, MenuItem, ServiceInfo, Source, TextStyle, UiNode, WidgetMenu,
    to_translate, tr, tr_with,
};

use super::Drawer;
use super::choosing::{Item, Shelf};
use super::importing::{About, Candidate, Chosen, Importing};
use crate::apps::app_words::{abilities, permissions};
use crate::apps::widgets::{
    button, column, dim, icon_list, input, page, row, scroll, section, shorten, spaced, split,
    text, with_menus,
};
use crate::question::visible;

const NO_APPS: &str = to_translate("Ask the agent for an app. When you like it, save it here.");

impl Drawer {
    pub fn default_view(&self) -> UiNode {
        let (toolbar, content, status) = match &self.model.importing {
            Some(importing) => (
                import_toolbar(importing),
                importing.view(&self.system.services),
                importing.status(),
            ),
            None => (self.toolbar(), self.apps(), self.status()),
        };
        // In a smaller window, some themes have no room for the three buttons.
        let window = page(tr("App drawer"), 800, 440, vec![toolbar, content, dim(status)]);
        with_menus(window, self.menus())
    }

    fn menus(&self) -> Vec<WidgetMenu> {
        let items = match self.selected() {
            Some(Item::App(_)) => vec![
                MenuItem::new("open", tr("Open"), IconName::Play).keys("enter"),
                MenuItem::line(),
                MenuItem::new("pin", tr("Add to the desktop"), IconName::Pin),
                MenuItem::new("export", tr("Export"), IconName::Export),
                MenuItem::new("remove", tr("Remove"), IconName::Trash).keys("delete backspace"),
            ],
            Some(Item::Window(_)) => vec![
                MenuItem::new("show", tr("Show"), IconName::Play).keys("enter"),
                MenuItem::new("save", tr("Save"), IconName::Save),
            ],
            None => return Vec::new(),
        };
        vec![WidgetMenu::new("pick", items)]
    }

    fn toolbar(&self) -> UiNode {
        row(vec![
            UiNode::icon_button(
                "import",
                IconName::Import,
                tr("Import an app or a theme from a file or a link"),
                true,
            ),
            input("find", &self.model.words, tr("Find an app")),
        ])
    }

    fn apps(&self) -> UiNode {
        let shelves = self.shelves();
        let chosen = shelves.iter().position(|shelf| *shelf == self.shelf());
        let shelves = shelves.into_iter().map(|shelf| match shelf {
            Shelf::All => (IconName::Apps, tr("All apps").into()),
            Shelf::Unsaved => (IconName::Agent, tr("Not saved").into()),
            Shelf::Tag(tag) => (IconName::Tag, tag),
        });
        let content = match self.selected() {
            Some(item) => split(0.5, self.table(&item), self.about(&item)),
            None => dim(self.why_empty()),
        };
        split(0.22, icon_list("shelf", shelves, chosen), content)
    }

    fn table(&self, selected: &Item) -> UiNode {
        let shown = self.shown();
        let icon = |item: &Item| match item {
            Item::App(app) => app.info.icon,
            Item::Window(window) => window.icon,
        };
        UiNode::Table {
            selected: None,
            drops: Vec::new(),
            id: "pick".into(),
            headers: [tr("Name"), tr("Tags")].map(String::from).to_vec(),
            rows: shown.iter().map(|it| vec![it.title().into(), it.tags().join(", ")]).collect(),
            icons: shown.iter().map(icon).collect(),
            selected_index: shown.iter().position(|item| item.id() == selected.id()),
        }
    }

    /// The selected app and what can be done with it.
    fn about(&self, item: &Item) -> UiNode {
        let (icon, line) = match item {
            Item::App(app) => (
                app.info.icon,
                tr_with(
                    "It can {abilities}",
                    &[("abilities", &abilities(&app.may.capabilities, &app.may.services))],
                ),
            ),
            Item::Window(window) => (window.icon, tr("Gone when you close it").into()),
        };
        let icon = UiNode::Icon { id: "picture".into(), name: icon, label: String::new() };
        let title = text(item.title(), TextStyle::Heading);
        let mut names = vec![title, dim(line)];
        if let Item::App(app) = item
            && !app.foreign.is_empty()
        {
            names.push(dim(tr_with(
                "With content from {sources}",
                &[("sources", &names_of(&app.foreign))],
            )));
        }
        let names = UiNode::Column { gap: Some(2), children: names };
        let mut children = vec![row(vec![icon, names])];
        match item {
            Item::App(app) => {
                let typed = self.model.new_tags.as_ref().filter(|(id, _)| *id == app.info.id);
                let tags = typed.map_or_else(|| app.tags.join(", "), |(_, tags)| tags.clone());
                children.extend([
                    row(vec![
                        UiNode::button("open", tr("Open"), ButtonKind::Primary),
                        button("export", tr("Export"), true),
                        button("remove", tr("Remove"), true),
                    ]),
                    UiNode::Separator,
                    dim(tr("Tags, with commas")),
                    input("tags", &tags, tr("time, kitchen")),
                ]);
            }
            Item::Window(_) => children.push(row(vec![
                UiNode::button("save", tr("Save"), ButtonKind::Primary),
                button("show", tr("Show"), true),
            ])),
        }
        scroll("about", children)
    }

    fn why_empty(&self) -> &'static str {
        match self.shelf() {
            _ if !self.model.words.trim().is_empty() => tr("No app has this name"),
            Shelf::Unsaved => tr("Every open app of the agent is saved"),
            _ => tr(NO_APPS),
        }
    }

    fn status(&self) -> String {
        if !self.model.news.is_empty() {
            return self.model.news.clone();
        }
        if self.model.new_tags.is_some() {
            return tr("Enter keeps the tags").into();
        }
        let count = match self.system.saved_apps.len() {
            1 => tr("1 app").into(),
            count => tr_with("{count} apps", &[("count", &count)]),
        };
        match self.unsaved().count() {
            0 => count,
            open => tr_with("{count}, and {open} not saved", &[("count", &count), ("open", &open)]),
        }
    }
}

/// How long the title of a stranger's app can be here.
const MAX_TITLE: usize = 60;

/// Where an app has something from.
fn names_of(sources: &[Source]) -> String {
    let names: Vec<String> = sources.iter().map(Source::to_string).collect();
    names.join(", ")
}

fn import_toolbar(importing: &Importing) -> UiNode {
    let ready = importing.about().is_some();
    let is_theme = matches!(importing.about(), Some(About::Theme(..)));
    let label = if is_theme { tr("Add and use") } else { tr("Add to the drawer") };
    let mut add = UiNode::button("add", label, ButtonKind::Primary);
    if let UiNode::Button { disabled, .. } = &mut add {
        *disabled = !ready;
    }
    row(vec![
        input("link", &importing.link, tr("Paste a link to an app or a theme and press Enter")),
        add,
        UiNode::icon_button("import", IconName::Close, tr("Cancel"), true),
    ])
}

impl Importing {
    fn view(&self, services: &[ServiceInfo]) -> UiNode {
        let files = self.files.iter().flatten();
        let path = match &self.chosen {
            Some(Chosen::File(path)) => Some(path),
            _ => None,
        };
        let chosen = files.clone().position(|it| Some(it) == path);
        let rows = files.map(|path| (IconName::File, path.clone()));
        let list = icon_list("file", rows, chosen);
        let about = match (&self.app, &self.chosen) {
            (Some(app), _) => app.view(&self.foreign, services),
            (None, Some(Chosen::Link(_))) => dim(tr("Reading the link…")),
            (None, _) => dim(tr("Paste a link or choose a file, and see what it is")),
        };
        split(0.35, list, about)
    }

    fn status(&self) -> String {
        match self.about() {
            Some(About::App(..)) => {
                return tr("It never gets more than this list. Add it only if you want all of it")
                    .into();
            }
            Some(About::Theme(..)) => {
                return tr("You can remove it in Settings, on the page Appearance").into();
            }
            None => {}
        }
        match self.files.as_ref().map(Vec::len) {
            None => tr("Looking for apps and themes…").into(),
            Some(0) => {
                tr("There is no app or theme in your SalmOS folder. You can copy one there").into()
            }
            Some(_) => tr("Nothing is kept before you add it").into(),
        }
    }
}

impl Candidate {
    fn view(&self, foreign: &[Source], services: &[ServiceInfo]) -> UiNode {
        let code =
            section(tr("What is in the file"), vec![text(visible(&self.code), TextStyle::Mono)]);
        let (title, about) = match &self.about {
            Ok(About::Theme(id, name)) => {
                let preview = UiNode::Preview {
                    id: "preview".into(),
                    theme: id.clone(),
                    label: String::new(),
                    selected: false,
                };
                let words = dim(tr("A theme is only colors and sizes. It can do nothing else."));
                (name.clone(), spaced(10, vec![preview, words]))
            }
            Ok(About::App(title, may)) => {
                let lines = permissions(&may.capabilities, &may.services, services);
                let line = |(what, rule)| spaced(2, vec![text(what, TextStyle::Normal), dim(rule)]);
                let title = shorten(&visible(title).replace('\n', " "), MAX_TITLE);
                (title, section(tr("This app can"), lines.into_iter().map(line).collect()))
            }
            Err(problem) => {
                (tr("This is no app and no theme").into(), text(visible(problem), TextStyle::Error))
            }
        };
        let names = vec![
            text(title, TextStyle::Heading),
            dim(tr_with("From {source}", &[("source", &names_of(foreign))])),
        ];
        column(vec![spaced(2, names), scroll("code", vec![about, UiNode::Separator, code])])
    }
}

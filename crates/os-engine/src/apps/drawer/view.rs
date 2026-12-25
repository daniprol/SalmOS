//! What the window shows.

use os_core::{ButtonKind, Capability, IconName, TextStyle, UiNode};

use super::Drawer;
use super::choosing::{Item, Shelf};
use super::importing::{Candidate, Importing};
use crate::apps::widgets::{button, column, dim, icon_list, input, page, row, scroll, split, text};

const NO_APPS: &str = "Ask the agent for an app with Ctrl+K. When you like it, save it here.";

impl Drawer {
    pub fn default_view(&self) -> UiNode {
        let (toolbar, content, status) = match &self.model.importing {
            Some(importing) => (import_toolbar(importing), importing.view(), importing.status()),
            None => (self.toolbar(), self.apps(), self.status()),
        };
        // In a smaller window, some themes have no room for the three buttons.
        page("App drawer", 800, 440, vec![toolbar, content, dim(status)])
    }

    fn toolbar(&self) -> UiNode {
        row(vec![
            UiNode::icon_button("import", IconName::Import, "Import an app from a file", true),
            input("find", &self.model.words, "Find an app"),
        ])
    }

    fn apps(&self) -> UiNode {
        let shelves = self.shelves();
        let chosen = shelves.iter().position(|shelf| *shelf == self.shelf());
        let shelves = shelves.into_iter().map(|shelf| match shelf {
            Shelf::All => (IconName::Apps, "All apps".into()),
            Shelf::Unsaved => (IconName::Agent, "Not saved".into()),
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
            id: "pick".into(),
            headers: ["Name", "Tags"].map(String::from).to_vec(),
            rows: shown.iter().map(|it| vec![it.title().into(), it.tags().join(", ")]).collect(),
            icons: shown.iter().map(icon).collect(),
            selected_index: shown.iter().position(|item| item.id() == selected.id()),
        }
    }

    /// The selected app and what can be done with it.
    fn about(&self, item: &Item) -> UiNode {
        let (icon, line) = match item {
            Item::App(app) => (app.info.icon, format!("It can {}", abilities(&app.capabilities))),
            Item::Window(window) => (window.icon, "Gone when you close it".into()),
        };
        let icon = UiNode::Icon { id: "picture".into(), name: icon, label: String::new() };
        let title = text(item.title(), TextStyle::Heading);
        let names = UiNode::Column { gap: Some(2), children: vec![title, dim(line)] };
        let mut children = vec![row(vec![icon, names])];
        match item {
            Item::App(app) => {
                let typed = self.model.new_tags.as_ref().filter(|(id, _)| *id == app.info.id);
                let tags = typed.map_or_else(|| app.tags.join(", "), |(_, tags)| tags.clone());
                children.extend([
                    row(vec![
                        UiNode::button("open", "Open", ButtonKind::Primary),
                        button("export", "Export", true),
                        button("remove", "Remove", true),
                    ]),
                    UiNode::Separator,
                    dim("Tags, with commas"),
                    input("tags", &tags, "time, kitchen"),
                ]);
            }
            Item::Window(_) => children.push(row(vec![
                UiNode::button("save", "Save", ButtonKind::Primary),
                button("show", "Show", true),
            ])),
        }
        scroll("about", children)
    }

    fn why_empty(&self) -> &'static str {
        match self.shelf() {
            _ if !self.model.words.trim().is_empty() => "No app has this name",
            Shelf::Unsaved => "Every open app of the agent is saved",
            _ => NO_APPS,
        }
    }

    fn status(&self) -> String {
        if !self.model.news.is_empty() {
            return self.model.news.clone();
        }
        if self.model.new_tags.is_some() {
            return "Enter keeps the tags".into();
        }
        let count = match self.system.saved_apps.len() {
            1 => "1 app".into(),
            count => format!("{count} apps"),
        };
        match self.unsaved().count() {
            0 => count,
            open => format!("{count}, and {open} not saved"),
        }
    }
}

fn import_toolbar(importing: &Importing) -> UiNode {
    let ready = importing.app.as_ref().is_some_and(|app| app.about.is_ok());
    let mut add = UiNode::button("add", "Add to the drawer", ButtonKind::Primary);
    if let UiNode::Button { disabled, .. } = &mut add {
        *disabled = !ready;
    }
    row(vec![
        text("Import an app", TextStyle::Normal),
        add,
        UiNode::icon_button("import", IconName::Close, "Cancel", true),
    ])
}

impl Importing {
    fn view(&self) -> UiNode {
        let files = self.files.iter().flatten();
        let chosen = files.clone().position(|path| Some(path) == self.path.as_ref());
        let rows = files.map(|path| (IconName::File, path.clone()));
        let list = icon_list("file", rows, chosen);
        let about = match &self.app {
            Some(app) => app.view(),
            None => dim("Choose a file to see what is in it"),
        };
        split(0.35, list, about)
    }

    fn status(&self) -> String {
        match self.files.as_ref().map(Vec::len) {
            None => "Looking for Lua files…".into(),
            Some(0) => "There is no Lua file in the workspace. Copy one there first".into(),
            Some(_) => {
                "It runs like every app of the agent: you are asked before it does harm".into()
            }
        }
    }
}

impl Candidate {
    fn view(&self) -> UiNode {
        let (title, line) = match &self.about {
            Ok((title, capabilities)) => {
                let line = format!("It can {}", abilities(capabilities));
                (title.as_str(), text(line, TextStyle::Normal))
            }
            Err(problem) => ("This is no app", text(problem.clone(), TextStyle::Error)),
        };
        let code = scroll("code", vec![text(shown_code(&self.code), TextStyle::Mono)]);
        column(vec![text(title, TextStyle::Heading), line, code])
    }
}

/// The code with a mark for each character that nobody could see.
fn shown_code(code: &str) -> String {
    let is_hidden = |it: char| {
        matches!(it, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}')
            || matches!(it, '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    code.chars().map(|it| if is_hidden(it) { char::REPLACEMENT_CHARACTER } else { it }).collect()
}

/// What an app may do, in words.
fn abilities(capabilities: &[Capability]) -> String {
    let words = capabilities.iter().map(|capability| match capability {
        Capability::FsRead => "read files",
        Capability::FsWrite => "write files",
        Capability::FsDelete => "delete files",
        Capability::Shell => "run commands",
        Capability::AskAgent => "ask the agent",
        Capability::Web => "use the web",
        Capability::Desktop => "control windows",
    });
    let words: Vec<&str> = words.collect();
    if words.is_empty() { "only show things".into() } else { words.join(", ") }
}

//! What the window shows.

use os_core::{ButtonKind, Capability, IconName, SavedApp, TextStyle, UiNode};

use super::Drawer;
use super::importing::{Candidate, Importing};
use crate::apps::widgets::{column, dim, icon_list, input, page, row, scroll, split, text};

const EMPTY: &str = "Ask the agent for an app with Ctrl+K. When you like it, save it here.";

impl Drawer {
    pub fn default_view(&self) -> UiNode {
        let (toolbar, content, status) = match &self.model.importing {
            Some(importing) => (import_toolbar(importing), importing.view(), importing.status()),
            None => (self.toolbar(), self.apps(), self.status()),
        };
        page("App drawer", 660, 420, vec![toolbar, content, dim(status)])
    }

    fn toolbar(&self) -> UiNode {
        if let Some(tags) = &self.model.new_tags {
            return row(vec![
                input("tags", tags, "Tags, separated by commas"),
                UiNode::icon_button("edit_tags", IconName::Close, "Cancel", true),
            ]);
        }
        let is_chosen = self.selected().is_some();
        let title = self.selected().map_or("Your apps", |app| &app.info.title);
        row(vec![
            text(title, TextStyle::Normal),
            UiNode::icon_button("open", IconName::Play, "Open", is_chosen),
            UiNode::icon_button("edit_tags", IconName::Pencil, "Change the tags", is_chosen),
            UiNode::icon_button("export", IconName::Save, "Export to a file", is_chosen),
            UiNode::icon_button("remove", IconName::Trash, "Remove", is_chosen),
            UiNode::icon_button("import", IconName::Plus, "Import from a file", true),
        ])
    }

    fn apps(&self) -> UiNode {
        let unsaved = self.system.windows.iter().filter(|window| window.unsaved);
        let mut children: Vec<UiNode> = unsaved
            .map(|window| {
                let save =
                    UiNode::button(&format!("save:{}", window.id), "Save", ButtonKind::Primary);
                row(vec![text(format!("{} is not saved", window.title), TextStyle::Normal), save])
            })
            .collect();
        children.push(if self.system.saved_apps.is_empty() { dim(EMPTY) } else { self.table() });
        let tags = self.all_tags();
        if tags.is_empty() {
            return column(children);
        }
        let selected = self.model.tag.as_ref().and_then(|tag| tags.iter().position(|it| it == tag));
        let selected = selected.map_or(0, |index| index + 1);
        let all = [(IconName::Shapes, "All apps".to_string())];
        let places = all.into_iter().chain(tags.into_iter().map(|tag| (IconName::Star, tag)));
        split(0.25, icon_list("tag", places, Some(selected)), column(children))
    }

    fn table(&self) -> UiNode {
        let row = |app: &SavedApp| {
            vec![app.info.title.clone(), app.tags.join(", "), abilities(&app.capabilities)]
        };
        let selected = self.model.selected.as_ref();
        UiNode::Table {
            id: "pick".into(),
            headers: ["Name", "Tags", "It can"].map(String::from).to_vec(),
            rows: self.shown().map(row).collect(),
            icons: self.shown().map(|app| app.info.icon).collect(),
            selected_index: self.shown().position(|app| Some(&app.info.id) == selected),
        }
    }

    fn status(&self) -> String {
        if self.model.new_tags.is_some() {
            return "Enter keeps the tags".into();
        }
        match (self.model.news.as_str(), self.shown().count()) {
            ("", 1) => "1 app".into(),
            ("", count) => format!("{count} apps"),
            (news, _) => news.into(),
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
                let line = format!("It can: {}", abilities(capabilities));
                (title.as_str(), text(line, TextStyle::Normal))
            }
            Err(problem) => ("This is no app", text(problem.clone(), TextStyle::Error)),
        };
        let code = scroll("code", vec![text(self.code.clone(), TextStyle::Mono)]);
        column(vec![text(title, TextStyle::Heading), line, code])
    }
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

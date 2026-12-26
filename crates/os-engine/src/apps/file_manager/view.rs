//! What the window shows.

use os_core::{IconName, TextStyle, UiNode, tr, tr_with};

use super::entry::Entry;
use super::finding::Finding;
use super::{HOME, Model, ROOT};
use crate::apps::widgets::{dim, icon_list, input, page, scroll, split, text};

impl Model {
    pub fn view(&self) -> UiNode {
        let content = match self.preview() {
            _ if self.finding.is_some() => self.finding.as_ref().map_or(dim(""), Finding::view),
            _ if self.entries.is_empty() => dim(tr("This folder is empty")),
            Some(preview) => split(0.6, self.table(), preview),
            None => self.table(),
        };
        let title = self.folder.rsplit('/').next().filter(|name| *name != ROOT);
        let content = split(0.27, self.places(), content);
        page(
            title.unwrap_or(tr("Files")),
            660,
            400,
            vec![self.toolbar(), content, dim(self.status())],
        )
    }

    fn toolbar(&self) -> UiNode {
        let children = if let Some(finding) = &self.finding {
            vec![
                input("find", &finding.words, tr("Name or text")),
                UiNode::icon_button("search", IconName::Close, tr("Close the search"), true),
            ]
        } else if let Some(name) = &self.new_name {
            // Enter creates the file.
            vec![
                input("name", name, tr("Name of the new file")),
                UiNode::icon_button("cancel", IconName::Close, tr("Cancel"), true),
            ]
        } else {
            let folders = self.folder.split('/').filter(|name| *name != ROOT);
            let path: Vec<&str> = [tr(HOME)].into_iter().chain(folders).collect();
            vec![
                UiNode::icon_button("up", IconName::Up, tr("Up"), self.folder != ROOT),
                text(path.join("  /  "), TextStyle::Normal),
                UiNode::icon_button("search", IconName::Search, tr("Search in this folder"), true),
                UiNode::icon_button("new_file", IconName::Plus, tr("New file"), true),
                UiNode::icon_button(
                    "delete",
                    IconName::Trash,
                    tr("Delete"),
                    self.selected.is_some(),
                ),
            ]
        };
        UiNode::Row { gap: None, children }
    }

    fn places(&self) -> UiNode {
        let top = self.folder.split('/').next();
        let selected = match top {
            Some(ROOT) => Some(0),
            top => {
                self.places.iter().position(|place| Some(place.as_str()) == top).map(|it| it + 1)
            }
        };
        let folders = self.places.iter().map(|place| (IconName::Folder, place.clone()));
        icon_list("place", [(IconName::Home, tr(HOME).into())].into_iter().chain(folders), selected)
    }

    /// The line at the bottom.
    fn status(&self) -> String {
        if let Some(finding) = &self.finding {
            return finding.status(&self.folder);
        }
        if let Some(name) = self.new_name.as_deref().map(str::trim) {
            return self.problem_with(name).unwrap_or(tr("Enter creates the file")).into();
        }
        let count = match self.entries.len() {
            1 => tr("1 item").into(),
            count => tr_with("{count} items", &[("count", &count)]),
        };
        match &self.selected {
            Some(name) => {
                tr_with("{count}, {name} selected", &[("count", &count), ("name", &name)])
            }
            None => count,
        }
    }

    fn table(&self) -> UiNode {
        let selected = self.selected.as_deref();
        let row = |entry: &Entry| vec![entry.name.clone(), entry.changed_text(), entry.size_text()];
        UiNode::Table {
            selected: None,
            drops: Vec::new(),
            id: "pick".into(),
            headers: [tr("Name"), tr("Changed"), tr("Size")].map(String::from).to_vec(),
            rows: self.entries.iter().map(row).collect(),
            icons: self.entries.iter().map(Entry::icon).collect(),
            selected_index: self.entries.iter().position(|e| Some(e.name.as_str()) == selected),
        }
    }

    /// The start of the selected file, when it is a text.
    fn preview(&self) -> Option<UiNode> {
        let content = self.preview.as_ref()?;
        let content = if content.is_empty() {
            dim(tr("An empty file"))
        } else {
            text(content.clone(), TextStyle::Normal)
        };
        Some(scroll("preview", vec![content]))
    }
}

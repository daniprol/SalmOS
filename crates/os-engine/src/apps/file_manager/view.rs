//! What the window shows.

use os_core::{IconName, Takes, TextStyle, UiNode, tr, tr_with};

use super::entry::{Entry, day_text};
use super::finding::Finding;
use super::{HOME, Model, ROOT};
use crate::apps::widgets::{
    dim, icon_list, input, page, scroll, split, text, with_menus, with_takes,
};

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
        let children = vec![self.toolbar(), content, dim(self.status())];
        let page = page(title.unwrap_or(tr("Files")), 660, 400, children);
        with_takes(with_menus(page, self.menus()), vec![self.takes()])
    }

    /// Whatever the person drops here goes into the folder that they see, and is selected then.
    fn takes(&self) -> Takes {
        Takes {
            id: "show".into(),
            label: tr("Put it in this folder").into(),
            endings: vec!["*".into()],
            folder: self.folder.clone(),
            folders: true,
            ..Takes::default()
        }
    }

    fn toolbar(&self) -> UiNode {
        let children = if let Some(finding) = &self.finding {
            vec![
                input("find", &finding.words, tr("Name or text")),
                UiNode::icon_button("search", IconName::Close, tr("Close the search"), true),
            ]
        } else if let Some(naming) = &self.naming {
            vec![
                self.name_input(naming),
                UiNode::icon_button("cancel", IconName::Close, tr("Cancel"), true),
            ]
        } else {
            let folders = self.folder.split('/').filter(|name| *name != ROOT);
            let path: Vec<&str> = [tr(HOME)].into_iter().chain(folders).collect();
            vec![
                UiNode::icon_button("up", IconName::Up, tr("Up"), self.folder != ROOT),
                text(path.join("  /  "), TextStyle::Normal),
                UiNode::icon_button("search", IconName::Search, tr("Search in this folder"), true),
                UiNode::icon_button("new_folder", IconName::NewFolder, tr("New folder"), true),
                UiNode::icon_button("new_file", IconName::Plus, tr("New file"), true),
                UiNode::icon_button(
                    "delete",
                    IconName::Trash,
                    tr("Delete"),
                    !self.selected.is_empty(),
                ),
            ]
        };
        UiNode::Row { gives: Default::default(), gap: None, children }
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
        let rows = [(IconName::Home, tr(HOME).into())].into_iter().chain(folders);
        let mut list = icon_list("place", rows, selected);
        if let UiNode::List { drops, items, .. } = &mut list {
            *drops = (0..items.len()).collect();
        }
        list
    }

    /// The line at the bottom.
    fn status(&self) -> String {
        if let Some(finding) = &self.finding {
            return finding.status(&self.folder);
        }
        if let Some(naming) = &self.naming {
            return self.name_status(naming);
        }
        if let Some(problem) = &self.problem {
            return problem.clone();
        }
        let count = match self.entries.len() {
            1 => tr("1 item").into(),
            count => tr_with("{count} items", &[("count", &count)]),
        };
        match &self.selected[..] {
            [] => count,
            [name] => tr_with("{count}, {name} selected", &[("count", &count), ("name", name)]),
            many => {
                tr_with("{count}, {many} selected", &[("count", &count), ("many", &many.len())])
            }
        }
    }

    fn table(&self) -> UiNode {
        let rows_of = |is_it: &dyn Fn(&Entry) -> bool| {
            let rows = self.entries.iter().enumerate();
            rows.filter(|(_, entry)| is_it(entry)).map(|(index, _)| index).collect::<Vec<_>>()
        };
        let selected = rows_of(&|entry| self.selected.contains(&entry.name));
        let cursor = rows_of(&|entry| Some(&entry.name) == self.cursor.as_ref()).first().copied();
        let row =
            |entry: &Entry| vec![entry.name.clone(), day_text(&entry.changed), entry.size_text()];
        UiNode::Table {
            selected_index: cursor.or(selected.first().copied()),
            selected: Some(selected),
            drops: rows_of(&|entry| entry.is_dir),
            gives: Vec::new(),
            id: "pick".into(),
            headers: [tr("Name"), tr("Changed"), tr("Size")].map(String::from).to_vec(),
            rows: self.entries.iter().map(row).collect(),
            icons: self.entries.iter().map(Entry::icon).collect(),
            tones: Vec::new(),
            tone_column: None,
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

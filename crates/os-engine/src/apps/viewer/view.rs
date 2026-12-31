//! How the Viewer looks: the list of a folder, or the open file with a toolbar and a line about it.

use os_core::{IconName, PictureFit, TextStyle, UiNode, tr, tr_with};

use super::{Model, ROOT};
use crate::apps::widgets::{bitmap, dim, icon_list, page, scroll, text};

impl Model {
    pub(super) fn view(&self) -> UiNode {
        let title = self.file.as_deref().unwrap_or(tr("Viewer"));
        if self.is_part {
            return page(title, 720, 540, vec![self.part_toolbar(title), self.content()]);
        }
        page(title, 720, 540, vec![self.toolbar(), self.content(), dim(self.status())])
    }

    fn content(&self) -> UiNode {
        match (&self.file, &self.picture) {
            (None, _) if self.is_part => scroll("empty", vec![dim(tr("No file is chosen yet"))]),
            (None, _) if self.entries.is_empty() => {
                scroll("empty", vec![dim(tr("There are no pictures or PDFs here"))])
            }
            (None, _) => {
                let rows = self.entries.iter().map(|entry| (entry.icon(), entry.name.clone()));
                icon_list("pick", rows, None)
            }
            (Some(_), None) => {
                let words = if self.loading.is_some() {
                    tr("Opening…")
                } else {
                    tr("This file can't be shown")
                };
                scroll("empty", vec![dim(words)])
            }
            (Some(file), Some(picture)) => {
                let shown = bitmap(picture.clone(), self.fit);
                match self.fit {
                    // Every page starts at its top.
                    PictureFit::Width => scroll(&format!("page:{file}:{}", self.page), vec![shown]),
                    _ => shown,
                }
            }
        }
    }

    /// The name of the file, and what one needs to read it. Everything else is one button away.
    fn part_toolbar(&self, name: &str) -> UiNode {
        let mut tools = vec![text(name, TextStyle::Strong)];
        if self.pages > 1 {
            let (back, forward) = self.page_buttons();
            tools.extend([back, text(self.where_it_is(), Default::default()), forward]);
        }
        if self.picture.is_some() {
            tools.push(self.fit_button());
        }
        let has_file = self.file.is_some();
        let open = tr("Open in Viewer");
        tools.push(UiNode::icon_button("open_whole", IconName::Picture, open, has_file));
        UiNode::Row { gives: Default::default(), gap: None, children: tools }
    }

    fn page_buttons(&self) -> (UiNode, UiNode) {
        let has_next = self.page + 1 < self.pages;
        (
            UiNode::icon_button("page_back", IconName::Back, tr("Previous page"), self.page > 0),
            UiNode::icon_button("page_forward", IconName::Forward, tr("Next page"), has_next),
        )
    }

    fn fit_button(&self) -> UiNode {
        let mut fit = UiNode::icon_button("fit", IconName::Fit, tr("As wide as the window"), true);
        if let UiNode::Button { active, .. } = &mut fit {
            *active = self.fit == PictureFit::Width;
        }
        fit
    }

    fn toolbar(&self) -> UiNode {
        let name = |name: &str| text(name, Default::default());
        if self.file.is_none() {
            let place = if self.folder == ROOT { tr("Home") } else { &self.folder };
            let up = UiNode::icon_button("up", IconName::Up, tr("Up"), self.folder != ROOT);
            return UiNode::Row {
                gives: Default::default(),
                gap: None,
                children: vec![up, name(place)],
            };
        }
        let button = UiNode::icon_button;
        // In a document the arrows turn its pages, and otherwise they go through the files.
        let (back, forward) = if self.pages > 1 {
            self.page_buttons()
        } else {
            let (before, after) = (self.neighbor(-1).is_some(), self.neighbor(1).is_some());
            (
                button("previous", IconName::Back, tr("Previous file"), before),
                button("next", IconName::Forward, tr("Next file"), after),
            )
        };
        let fit = self.fit_button();
        let list = button("list", IconName::Menu, tr("All files"), true);
        UiNode::Row {
            gives: Default::default(),
            gap: None,
            children: vec![list, back, forward, name(&self.where_it_is()), fit],
        }
    }

    /// The line at the bottom.
    fn status(&self) -> String {
        if self.file.is_none() {
            let files = self.entries.iter().filter(|entry| !entry.is_dir).count();
            return if files == 1 {
                tr("1 file").into()
            } else {
                tr_with("{count} files", &[("count", &files)])
            };
        }
        match self.picture {
            Some(_) if self.pages > 1 => tr_with("{count} pages", &[("count", &self.pages)]),
            Some(_) => format!("{} × {}", self.width, self.height),
            None => String::new(),
        }
    }

    /// The page of a document, or else the place of the file in its folder. The title of the window
    /// has the name already.
    fn where_it_is(&self) -> String {
        if self.pages > 1 {
            return tr_with(
                "Page {number} of {count}",
                &[("number", &(self.page + 1)), ("count", &self.pages)],
            );
        }
        match self.place().filter(|(_, files)| files.len() > 1) {
            Some((index, files)) => tr_with(
                "File {number} of {count}",
                &[("number", &(index + 1)), ("count", &files.len())],
            ),
            None => String::new(),
        }
    }
}

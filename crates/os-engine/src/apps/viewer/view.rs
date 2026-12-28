//! How the Viewer looks: the list of a folder, or the open file with a toolbar and a line about it.

use os_core::{IconName, PictureFit, UiNode, tr, tr_with};

use super::{Model, ROOT};
use crate::apps::widgets::{bitmap, dim, icon_list, page, scroll, text};

impl Model {
    pub(super) fn view(&self) -> UiNode {
        let content = match (&self.file, &self.picture) {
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
        };
        let title = self.file.as_deref().unwrap_or(tr("Viewer"));
        page(title, 720, 540, vec![self.toolbar(), content, dim(self.status())])
    }

    fn toolbar(&self) -> UiNode {
        let name = |name: &str| text(name, Default::default());
        if self.file.is_none() {
            let place = if self.folder == ROOT { tr("Home") } else { &self.folder };
            let up = UiNode::icon_button("up", IconName::Up, tr("Up"), self.folder != ROOT);
            return UiNode::Row { gap: None, children: vec![up, name(place)] };
        }
        let button = UiNode::icon_button;
        // In a document the arrows turn its pages, and otherwise they go through the files.
        let (back, forward) = if self.pages > 1 {
            let has_next = self.page + 1 < self.pages;
            (
                button("page_back", IconName::Back, tr("Previous page"), self.page > 0),
                button("page_forward", IconName::Forward, tr("Next page"), has_next),
            )
        } else {
            let (before, after) = (self.neighbor(-1).is_some(), self.neighbor(1).is_some());
            (
                button("previous", IconName::Back, tr("Previous file"), before),
                button("next", IconName::Forward, tr("Next file"), after),
            )
        };
        let mut fit = button("fit", IconName::Fit, tr("As wide as the window"), true);
        if let UiNode::Button { active, .. } = &mut fit {
            *active = self.fit == PictureFit::Width;
        }
        let list = button("list", IconName::Menu, tr("All files"), true);
        UiNode::Row {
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

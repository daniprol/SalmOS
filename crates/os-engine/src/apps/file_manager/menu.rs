//! What a right click in Files offers.

use os_core::{IconName, MenuItem, WidgetMenu, tr};

use super::Model;

impl Model {
    pub fn menus(&self) -> Vec<WidgetMenu> {
        if let Some(finding) = &self.finding {
            let has_hits = !finding.hits.is_empty();
            let items = vec![
                MenuItem::new("open_hit", tr("Open"), IconName::Play).enabled(has_hits),
                MenuItem::new("show_hit", tr("Show in its folder"), IconName::Folder)
                    .enabled(has_hits),
            ];
            return vec![WidgetMenu::new("hit", items)];
        }
        let (has_any, has_one) = (!self.selected.is_empty(), self.only_chosen().is_some());
        let paste = || {
            MenuItem::new("paste", tr("Paste"), IconName::Paste)
                .keys("ctrl+v")
                .enabled(!self.copied.paths.is_empty())
        };
        let of_files = vec![
            MenuItem::new("open", tr("Open"), IconName::Play).keys("enter").enabled(has_one),
            MenuItem::line(),
            MenuItem::new("cut", tr("Cut"), IconName::Cut).keys("ctrl+x").enabled(has_any),
            MenuItem::new("copy", tr("Copy"), IconName::Copy).keys("ctrl+c").enabled(has_any),
            paste(),
            MenuItem::line(),
            MenuItem::new("rename", tr("Rename"), IconName::Pencil).keys("f2").enabled(has_one),
            MenuItem::new("pin", tr("Add to the desktop"), IconName::Pin).enabled(has_any),
            MenuItem::new("delete", tr("Delete"), IconName::Trash)
                .keys("delete backspace")
                .enabled(has_any),
        ];
        let of_folder = vec![
            MenuItem::new("new_folder", tr("New folder"), IconName::NewFolder).keys("ctrl+shift+n"),
            MenuItem::new("new_file", tr("New file"), IconName::Plus),
            MenuItem::line(),
            paste(),
        ];
        vec![WidgetMenu::new("pick", of_files), WidgetMenu::new("", of_folder)]
    }
}

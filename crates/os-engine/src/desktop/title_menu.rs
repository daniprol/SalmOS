//! What a right click on the title of a window offers besides its place and size, and which windows can't be
//! shared.

use os_core::{IconName, MenuItem, TITLE_MENU, UiNode, WidgetMenu, tr};

use super::Window;
use crate::apps::needs_one_window;
use crate::runtime::Runtime;

impl Runtime {
    /// Puts the menu of the OS in the place of whatever the app has there.
    pub(super) fn with_title_menu(&self, window: &Window, mut view: UiNode) -> UiNode {
        if let UiNode::Window { menus, .. } = &mut view {
            menus.retain(|menu| menu.of != TITLE_MENU);
            let items = self.title_items(window);
            if !items.is_empty() {
                menus.push(WidgetMenu::new(TITLE_MENU, items));
            }
        }
        view
    }

    fn title_items(&self, window: &Window) -> Vec<MenuItem> {
        let mut items = self.screen_items(window);
        items.extend(self.view_items(window));
        items.extend(self.change_items(window));
        // Without a network there is nobody to share with.
        if self.join.is_some() && !self.is_visit(&window.id) {
            let why_not = self.why_not_shared(window);
            let share = MenuItem::new("os.offer", why_not.unwrap_or(tr("Share…")), IconName::Share);
            items.push(share.enabled(why_not.is_none()));
        }
        items
    }

    /// Why nobody else can see this window. Whoever shares one window means that one, and not everything on
    /// their computer.
    pub(crate) fn why_not_shared(&self, window: &Window) -> Option<&'static str> {
        if window.source.is_none() && needs_one_window(&window.app_id) {
            return Some(tr("Can't be shared: it is about your whole computer"));
        }
        if window.trial.is_some() {
            return Some(tr("Can't be shared before it is installed"));
        }
        if self.is_visit(&window.id) {
            return Some(tr("Can't be shared: it is from another computer"));
        }
        let is_running = self.programs.iter().any(|program| program.request.window_id == window.id);
        is_running.then(|| tr("Can't be shared while a command runs"))
    }
}

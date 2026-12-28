//! What is drawn above everything else.

use os_core::UiNode;
use os_look::skin::hex;
use os_look::widgets::MenuRow;

use super::Painter;
use crate::ui::icons::{app_picture, sign};
use crate::ui::layout::{Placed, Popup};

impl Painter<'_> {
    /// The items of an open menu or select, or of the menu after a right click.
    pub(super) fn popup(&mut self, popup: &Popup) {
        self.ui.menu(popup.rect.into());
        let has_icons = popup.items.iter().any(|item| item.icon.is_some());
        // What a right click offers are things to do, and no apps.
        let picture = if popup.is_context { sign } else { app_picture };
        for (index, item) in popup.items.iter().enumerate() {
            let on = popup.highlighted == Some(index);
            if item.is_divider() {
                self.ui.menu_rule(item.rect.into());
            } else {
                let row = MenuRow {
                    icon: item.icon.map(picture),
                    is_line: popup.is_context,
                    has_icons,
                    label: &item.label,
                    keys: &item.keys,
                    on,
                    off: !item.can_choose(),
                };
                self.ui.menu_row(item.rect.into(), &row);
            }
        }
    }

    /// The diagonal stripes that only the real permission question has. They cover the separator
    /// that is its first child.
    pub(super) fn hazard_band(&mut self, question: &[Placed]) {
        let is_line = |placed: &&Placed| matches!(&*placed.node, UiNode::Separator);
        if let Some(top) = question.iter().find(is_line) {
            self.ui.canvas.stripes(top.rect.into(), 9.0, hex(0xffc400), hex(0x1c1c1c));
        }
    }
}

//! What is drawn above everything else.

use os_core::UiNode;
use os_look::skin::hex;

use super::Painter;
use crate::ui::icons::app_picture;
use crate::ui::layout::{Placed, Popup};

impl Painter<'_> {
    /// The items of an open menu or select.
    pub(super) fn popup(&mut self, popup: &Popup) {
        self.ui.menu(popup.rect.into());
        for (index, item) in popup.items.iter().enumerate() {
            let on = popup.highlighted == Some(index);
            if item.is_divider() {
                self.ui.menu_rule(item.rect.into());
            } else {
                let icon = item.icon.map(app_picture);
                self.ui.menu_row(item.rect.into(), icon, &item.label, "", on);
            }
        }
    }

    /// The diagonal stripes that only the real permission question has. They cover the separator
    /// that is its first child.
    pub(super) fn hazard_band(&mut self, question: &[Placed]) {
        let is_line = |placed: &&Placed| matches!(&*placed.node, UiNode::Separator);
        if let Some(top) = question.iter().find(is_line) {
            self.ui.c.stripes(top.rect.into(), 9.0, hex(0xffc400), hex(0x1c1c1c));
        }
    }
}

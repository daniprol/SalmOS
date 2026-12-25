//! The items of the open menu or select.

use os_core::{IconName, UiNode};
use os_look::Theme;
use os_look::widgets::MENU_RULE;

use super::Placed;
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::{ViewState, WidgetKey};

/// The least width of a menu.
const LEAST_W: i32 = 160;

#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    /// The menu or select that it belongs to.
    pub owner: WidgetKey,
    pub rect: Rect,
    pub items: Vec<PopupItem>,
    pub highlighted: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PopupItem {
    pub label: String,
    pub icon: Option<IconName>,
    pub rect: Rect,
}

impl PopupItem {
    /// The item `"-"` is a line that can't be chosen.
    pub fn is_divider(&self) -> bool {
        self.label == "-"
    }
}

/// The popup of `owner`: below it, or above it when there is no room, as at the taskbar.
pub fn popup_of(owner: &Placed, view: &ViewState, theme: &Theme, screen: Rect) -> Option<Popup> {
    let (labels, icons, min_w, selected) = match &*owner.node {
        UiNode::Menu { items, icons, .. } => (items, icons.as_slice(), 0, None),
        UiNode::Select { options, selected_index, .. } => {
            (options, &[][..], owner.rect.w, Some(*selected_index))
        }
        _ => return None,
    };
    let is_line = |label: &String| label == "-";
    let height_of = |label| px(if is_line(label) { MENU_RULE } else { theme.menu_row_h() });
    let widths = labels.iter().map(|label| px(theme.menu_w(label, !icons.is_empty())));
    let w = widths.max().unwrap_or(0).max(min_w).max(LEAST_W);
    let pad = px(theme.menu_pad());
    let h = labels.iter().map(height_of).sum::<i32>() + pad * 2;
    let x = owner.rect.x.min(screen.w - w - 4).max(1);
    let gap = if theme.is_classic() { 0 } else { 4 };
    let (below, above) = (owner.rect.bottom() + gap, owner.rect.y - gap - h);
    let y = if below + h + 4 > screen.h && above > 0 { above } else { below };
    let y = y.min(screen.h - h - 4).max(1);
    let mut top = y + pad;
    let items = labels.iter().enumerate().map(|(index, label)| {
        let rect = Rect::new(x, top, w, height_of(label));
        top += rect.h;
        PopupItem { label: label.clone(), icon: icons.get(index).copied(), rect }
    });
    Some(Popup {
        owner: WidgetKey::new(owner.window, owner.id().unwrap_or_default()),
        rect: Rect::new(x, y, w, h),
        items: items.collect(),
        highlighted: view.popup_item.or(selected),
    })
}

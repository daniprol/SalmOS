//! The items of the open menu or select.

use os_core::{Theme, UiNode};

use super::Placed;
use super::size::row_height;
use crate::ui::font::text_width;
use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;
use crate::ui::view_state::{ViewState, WidgetKey};

#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    /// The menu or select that it belongs to.
    pub owner: WidgetKey,
    pub rect: Rect,
    pub items: Vec<PopupItem>,
    pub highlighted: Option<usize>,
    /// The mouse is on the highlighted item, so a light patch is enough to see it.
    pub is_pointed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PopupItem {
    pub label: String,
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
    let (labels, min_w, selected) = match &*owner.node {
        UiNode::Menu { items, .. } => (items, 0, None),
        UiNode::Select { options, selected_index, .. } => {
            (options, owner.rect.w, Some(*selected_index))
        }
        _ => return None,
    };
    let item_h = row_height(theme) + 2;
    let widths = labels.iter().map(|label| text_width(theme.control_font.into(), label) + 18);
    let w = widths.max().unwrap_or(0).max(min_w);
    let h = labels.len() as i32 * item_h + 6;
    let x = owner.rect.x.min(screen.w - w - 3).max(1);
    let gap = if is_smooth(theme) { 2 } else { 0 };
    let (below, above) = (owner.rect.bottom() + gap, owner.rect.y - gap - h);
    let y = if below + h + 3 > screen.h && above > 0 { above } else { below };
    let y = y.min(screen.h - h - 3).max(1);
    let items = labels.iter().zip(0..).map(|(label, index)| PopupItem {
        label: label.clone(),
        rect: Rect::new(x, y + 3 + index * item_h, w, item_h),
    });
    Some(Popup {
        owner: WidgetKey::new(owner.window, owner.id().unwrap_or_default()),
        rect: Rect::new(x, y, w, h),
        items: items.collect(),
        highlighted: view.popup_item.or(selected),
        is_pointed: view.popup_item.is_some() && view.popup_item == view.hovered_item,
    })
}

//! The items of the open menu or select, and of the menu after a right click.

use os_core::{Desktop, IconName, UiNode};
use os_look::Theme;
use os_look::widgets::{MENU_RULE, MenuRow};

use super::{Placed, ScreenLayout};
use crate::ui::context_menu::{About, ContextMenu, Does, Entry, entries};
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::{ViewState, WidgetKey};

/// The least width of a menu.
const LEAST_W: i32 = 160;
/// Between a menu and the edges of the screen.
const EDGE: i32 = 4;

#[derive(Debug, Clone, PartialEq)]
pub struct Popup {
    /// The menu or select that it belongs to. After a right click, the widget that it is about.
    pub owner: WidgetKey,
    pub rect: Rect,
    pub items: Vec<PopupItem>,
    pub highlighted: Option<usize>,
    /// It is from a right click.
    pub is_context: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PopupItem {
    pub label: String,
    pub icon: Option<IconName>,
    /// The keys that do the same, as people write them.
    pub keys: String,
    pub does: Does,
    pub rect: Rect,
}

impl PopupItem {
    /// The item `"-"` is a line that can't be chosen.
    pub fn is_divider(&self) -> bool {
        self.label == "-"
    }

    pub fn can_choose(&self) -> bool {
        self.does != Does::Nothing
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
    let entry = |(index, label): (usize, &String)| Entry {
        label: label.clone(),
        icon: icons.get(index).copied(),
        keys: String::new(),
        does: if label == "-" { Does::Nothing } else { Does::Pick(index) },
    };
    let entries: Vec<Entry> = labels.iter().enumerate().map(entry).collect();
    let (w, h) = size_of(&entries, theme);
    let w = w.max(min_w);
    let x = owner.rect.x.min(screen.w - w - EDGE).max(1);
    let gap = if theme.is_classic() { 0 } else { 4 };
    let (below, above) = (owner.rect.bottom() + gap, owner.rect.y - gap - h);
    let y = if below + h + EDGE > screen.h && above > 0 { above } else { below };
    let y = y.min(screen.h - h - EDGE).max(1);
    Some(Popup {
        owner: WidgetKey::new(owner.window, owner.id().unwrap_or_default()),
        rect: Rect::new(x, y, w, h),
        items: rows_of(entries, Rect::new(x, y, w, h), theme),
        highlighted: view.popup_item.or(selected),
        is_context: false,
    })
}

/// The menu after a right click, with its corner at the mouse. Where there is no room, it opens to the
/// other side.
pub fn context_popup(
    menu: &ContextMenu,
    desktop: &Desktop,
    view: &ViewState,
    layout: &ScreenLayout,
    theme: &Theme,
) -> Option<Popup> {
    let entries = entries(&menu.about, desktop, view, layout);
    if entries.is_empty() {
        return None;
    }
    let (w, h) = size_of(&entries, theme);
    let place = |at: i32, size: i32, end: i32| {
        let other_side = if at - size >= EDGE { at - size } else { end - size - EDGE };
        let is_beyond = at + size + EDGE > end;
        (if is_beyond { other_side } else { at }).max(1)
    };
    let rect =
        Rect::new(place(menu.at.0, w, layout.width), place(menu.at.1, h, layout.height), w, h);
    let items = rows_of(entries, rect, theme);
    let highlighted = match &menu.picked {
        Some(picked) => items.iter().position(|item| item.does == *picked && item.can_choose()),
        None if menu.by_keys => items.iter().position(PopupItem::can_choose),
        None => None,
    };
    let owner = match &menu.about {
        About::Widget(key) | About::Place(key) => key.clone(),
        About::Window { id, .. } => WidgetKey::new(id, ""),
    };
    Some(Popup { owner, rect, items, highlighted, is_context: true })
}

fn height_of(entry: &Entry, theme: &Theme) -> i32 {
    px(if entry.label == "-" { MENU_RULE } else { theme.menu_row_h() })
}

fn size_of(entries: &[Entry], theme: &Theme) -> (i32, i32) {
    let has_icons = entries.iter().any(|entry| entry.icon.is_some());
    let width = |entry: &Entry| {
        let row =
            MenuRow { label: &entry.label, keys: &entry.keys, has_icons, ..MenuRow::default() };
        px(theme.menu_w(&row))
    };
    let w = entries.iter().map(width).max().unwrap_or(0).max(LEAST_W);
    let h: i32 = entries.iter().map(|entry| height_of(entry, theme)).sum();
    (w, h + px(theme.menu_pad()) * 2)
}

fn rows_of(entries: Vec<Entry>, menu: Rect, theme: &Theme) -> Vec<PopupItem> {
    let mut top = menu.y + px(theme.menu_pad());
    let rows = entries.into_iter().map(|entry| {
        let rect = Rect::new(menu.x, top, menu.w, height_of(&entry, theme));
        top += rect.h;
        let Entry { label, icon, keys, does } = entry;
        PopupItem { label, icon, keys, does, rect }
    });
    rows.collect()
}

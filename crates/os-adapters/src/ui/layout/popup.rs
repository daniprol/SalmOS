//! The items of the open menu or select, and of the menu after a right click.

use os_core::{Desktop, IconName, UiNode};
use os_look::Theme;
use os_look::widgets::{MENU_RULE, MenuRow};

use super::calendar::{CalendarPart, calendar_of};
use super::{MarkBox, MarkCard, Placed, ScreenLayout};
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
    /// What it says about a mark, above its items.
    pub card: Option<MarkCard>,
    /// Its items are the days of a month.
    pub calendar: Option<CalendarPart>,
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
    if let Some(calendar) = calendar_of(owner, view, theme, screen) {
        return Some(calendar);
    }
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
    let rows = Heights::new(&entries, theme, screen.h);
    let (w, h) = (width_of(&entries, theme), rows.all);
    let w = w.max(min_w);
    let (x, y) = beside(owner.rect, (w, h), theme, screen);
    Some(Popup {
        owner: WidgetKey::new(owner.window, owner.id().unwrap_or_default()),
        rect: Rect::new(x, y, w, h),
        items: rows_of(entries, Rect::new(x, y, w, h), &rows),
        highlighted: view.popup_item.or(selected),
        is_context: false,
        card: None,
        calendar: None,
    })
}

/// The corner of something that opens below its widget, or above it when there is no room.
pub fn beside(owner: Rect, (w, h): (i32, i32), theme: &Theme, screen: Rect) -> (i32, i32) {
    let x = owner.x.min(screen.w - w - EDGE).max(1);
    let gap = if theme.is_classic() { 0 } else { 4 };
    let (below, above) = (owner.bottom() + gap, owner.y - gap - h);
    let y = if below + h + EDGE > screen.h && above > 0 { above } else { below };
    (x, y.min(screen.h - h - EDGE).max(1))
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
    let entries = entries(menu, desktop, view, layout);
    let mark = menu.mark.and_then(|id| layout.marks.iter().find(|it| it.mark.id == id));
    let card = mark.and_then(|it| MarkCard::new(it.mark, theme));
    if entries.is_empty() && card.is_none() {
        return None;
    }
    let rows = Heights::new(&entries, theme, layout.height);
    let card_h = card.as_ref().map_or(0, |card| card.h);
    let card_w = card.as_ref().map_or(0, |_| MarkCard::width(theme));
    let (w, h) = (width_of(&entries, theme).max(card_w), rows.all + card_h);
    let place = |at: i32, size: i32, end: i32| {
        let other_side = if at - size >= EDGE { at - size } else { end - size - EDGE };
        let is_beyond = at + size + EDGE > end;
        (if is_beyond { other_side } else { at }).max(1)
    };
    let (x, y) = match (&menu.about, mark.and_then(first_area)) {
        // Beside what it is about, so that the person sees both.
        (About::Mark { .. }, Some(area)) => {
            beside(area, (w, h), theme, Rect::new(0, 0, layout.width, layout.height))
        }
        _ => (place(menu.at.0, w, layout.width), place(menu.at.1, h, layout.height)),
    };
    let rect = Rect::new(x, y, w, h);
    let items = rows_of(entries, Rect { y: y + card_h, ..rect }, &rows);
    let card = card.map(|card| card.at(x, y));
    let highlighted = match &menu.picked {
        Some(picked) => items.iter().position(|item| item.does == *picked && item.can_choose()),
        None if menu.by_keys => items.iter().position(PopupItem::can_choose),
        None => None,
    };
    let owner = match &menu.about {
        About::Widget(key) | About::Place(key) => key.clone(),
        About::Window { id, .. } | About::Mark { window: id } => WidgetKey::new(id, ""),
    };
    Some(Popup { owner, rect, items, highlighted, is_context: true, card, calendar: None })
}

fn first_area(mark: &MarkBox) -> Option<Rect> {
    mark.areas.first().copied()
}

/// How high a menu is, and its rows.
struct Heights {
    all: i32,
    row: i32,
    pad: i32,
}

impl Heights {
    /// A long menu with large letters gets lower rows, so that its last items are still on the screen.
    fn new(entries: &[Entry], theme: &Theme, screen_h: i32) -> Heights {
        let pad = px(theme.menu_pad());
        let rules = entries.iter().filter(|entry| is_rule(entry)).count() as i32;
        let (rows, around) = (entries.len() as i32 - rules, rules * px(MENU_RULE) + pad * 2);
        let most = (screen_h - EDGE * 2 - around) / rows.max(1);
        let row = px(theme.menu_row_h()).min(most).max(px(theme.body.size) + 2);
        Heights { all: rows * row + around, row, pad }
    }

    fn of(&self, entry: &Entry) -> i32 {
        if is_rule(entry) { px(MENU_RULE) } else { self.row }
    }
}

fn is_rule(entry: &Entry) -> bool {
    entry.label == "-"
}

fn width_of(entries: &[Entry], theme: &Theme) -> i32 {
    let has_icons = entries.iter().any(|entry| entry.icon.is_some());
    let width = |entry: &Entry| {
        let row =
            MenuRow { label: &entry.label, keys: &entry.keys, has_icons, ..MenuRow::default() };
        px(theme.menu_w(&row))
    };
    entries.iter().map(width).max().unwrap_or(0).max(LEAST_W)
}

fn rows_of(entries: Vec<Entry>, menu: Rect, heights: &Heights) -> Vec<PopupItem> {
    let mut top = menu.y + heights.pad;
    let rows = entries.into_iter().map(|entry| {
        let rect = Rect::new(menu.x, top, menu.w, heights.of(&entry));
        top += rect.h;
        let Entry { label, icon, keys, does } = entry;
        PopupItem { label, icon, keys, does, rect }
    });
    rows.collect()
}

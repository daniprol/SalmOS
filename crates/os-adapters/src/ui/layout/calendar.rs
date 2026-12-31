//! The calendar below a date field: a month with its weeks, and the buttons for other months.

use os_core::{Date, UiNode, to_translate, tr, weekday_names};
use os_look::Theme;

use super::Placed;
use super::popup::{Popup, PopupItem, beside};
use crate::ui::context_menu::Does;
use crate::ui::rect::{Rect, px};
use crate::ui::view_state::{ViewState, WidgetKey};

/// Always as many weeks as the longest month needs, so that nothing jumps.
const WEEKS: i32 = 6;
/// Where nobody knows what day it is, and nothing is chosen.
const SOME_DAY: Date = Date::of(2026, 1, 1);
/// How far the buttons beside the month go, from left to right.
pub const STEPS: [i64; 4] = [-12, -1, 1, 12];

/// What a calendar has besides its days and buttons, which are the items of the popup.
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarPart {
    /// Such as `March 2027`.
    pub month: (String, Rect),
    pub weekdays: Vec<(String, Rect)>,
    /// The month that shows, as its first day.
    pub first: Date,
    pub chosen: Option<Date>,
    pub today: Option<Date>,
}

/// The days that a field takes.
#[derive(Debug, Clone, Copy)]
pub struct Range {
    least: Option<Date>,
    most: Option<Date>,
}

impl Range {
    pub fn of(field: &UiNode) -> Range {
        let UiNode::DateInput { min, max, .. } = field else { return Range::ALL };
        let read = |day: &Option<String>| Date::read(day.as_deref()?);
        Range { least: read(min), most: read(max) }
    }

    const ALL: Range = Range { least: None, most: None };

    pub fn has(self, day: Date) -> bool {
        self.nearest(day) == day
    }

    /// The day itself, or the first or last one that the field takes.
    pub fn nearest(self, day: Date) -> Date {
        let day = self.most.map_or(day, |most| day.min(most));
        self.least.map_or(day, |least| day.max(least))
    }
}

/// The day that the keyboard is on.
pub fn day_of(field: &UiNode, view: &ViewState) -> Date {
    let UiNode::DateInput { value, .. } = field else { return SOME_DAY };
    let start = || Date::read(value).or(view.today).unwrap_or(SOME_DAY);
    let typed = typed_day(field, view);
    typed.unwrap_or_else(|| Range::of(field).nearest(view.day.unwrap_or_else(start)))
}

/// The day that the person has typed. `None` while it is no whole day, or none that the field takes.
pub fn typed_day(field: &UiNode, view: &ViewState) -> Option<Date> {
    let UiNode::DateInput { value, .. } = field else { return None };
    let near = Date::read(value).or(view.today).unwrap_or(SOME_DAY);
    let range = Range::of(field);
    // In December "10 Feb" is a day of the next year where the field takes no past days.
    [0, 1, 12, -1, -12].into_iter().find_map(|months| {
        let day = Date::typed(&view.typed_day, near.plus_months(months));
        day.filter(|day| range.has(*day))
    })
}

/// `None` for a widget that is no date field.
pub fn calendar_of(owner: &Placed, view: &ViewState, theme: &Theme, screen: Rect) -> Option<Popup> {
    let UiNode::DateInput { value, .. } = &*owner.node else { return None };
    let range = Range::of(&owner.node);
    let day = day_of(&owner.node, view);
    let first = day.first_of_month();
    let january = Date::of(first.parts().0, 1, 1);
    let months: Vec<_> = (0..12).map(|n| january.plus_months(n).month_name()).collect();
    let (cell, pad) = (px(theme.day_size(&months)), px(theme.calendar_pad()));
    let small_h = px(theme.label_h());
    let foot_h = px(theme.control_h);
    let (w, h) = (cell * 7 + pad * 2, cell * (WEEKS + 1) + small_h + foot_h + pad * 3);
    let (x, y) = beside(owner.rect, (w, h), theme, screen);
    let rect = Rect::new(x, y, w, h);
    let (left, top) = (x + pad, y + pad);

    let item = |label: String, does: Does, rect: Rect| PopupItem {
        label,
        icon: None,
        keys: String::new(),
        does,
        rect,
    };
    let button = |(at, months): (usize, i64)| {
        let column = if at < 2 { at as i32 } else { at as i32 + 3 };
        let other = first.plus_months(months);
        // A month in which no day can be chosen is of no use.
        let last = other.plus_months(1).plus_days(-1);
        let nearest = range.nearest(other);
        let does = if nearest <= last && nearest >= other && other != first {
            Does::Month(months)
        } else {
            Does::Nothing
        };
        item(String::new(), does, Rect::new(left + column * cell, top, cell, cell))
    };
    let mut items: Vec<_> = STEPS.into_iter().enumerate().map(button).collect();
    let weeks_top = top + cell + small_h;
    let start = first.plus_days(-first.weekday());
    for index in 0..i64::from(WEEKS * 7) {
        let day = start.plus_days(index);
        let place = Rect::new(
            left + (index % 7) as i32 * cell,
            weeks_top + (index / 7) as i32 * cell,
            cell,
            cell,
        );
        let does = if range.has(day) { Does::Day(day.to_string()) } else { Does::Nothing };
        items.push(item(day.parts().2.to_string(), does, place));
    }
    let is_half_typed = !view.typed_day.is_empty() && typed_day(&owner.node, view).is_none();
    let highlighted = items.iter().position(|item| item.does == Does::Day(day.to_string()));
    let foot = Rect::new(left, rect.bottom() - pad - foot_h, w - pad * 2, foot_h);
    let words = |label: &'static str, does: Does, at_end: bool| {
        let label = tr(label).to_string();
        let w = px(theme.button_w(&label, false));
        let x = if at_end { foot.right() - w } else { foot.x };
        item(label, does, Rect::new(x, foot.y, w, foot.h))
    };
    if let Some(today) = view.today.filter(|today| range.has(*today)) {
        items.push(words(to_translate("Today"), Does::Day(today.to_string()), false));
    }
    if !value.is_empty() {
        items.push(words(to_translate("Clear"), Does::Day(String::new()), true));
    }
    let weekdays = weekday_names().into_iter().zip(0..);
    let weekday = |(name, at)| (name, Rect::new(left + at * cell, top + cell, cell, small_h));
    Some(Popup {
        owner: WidgetKey::new(owner.window, owner.id().unwrap_or_default()),
        rect,
        items,
        highlighted: view.popup_item.or(highlighted.filter(|_| !is_half_typed)),
        is_context: false,
        card: None,
        calendar: Some(CalendarPart {
            month: (first.month_name(), Rect::new(left + cell * 2, top, cell * 3, cell)),
            weekdays: weekdays.map(weekday).collect(),
            first,
            chosen: Date::read(value),
            today: view.today,
        }),
    })
}

//! What is drawn above everything else.

use os_core::{Date, TextStyle, UiNode};
use os_look::skin::hex;
use os_look::theme::State;
use os_look::widgets::{DayLook, Kind, MenuRow};

use super::Painter;
use crate::ui::context_menu::Does;
use crate::ui::icons::{app_picture, sign};
use crate::ui::layout::{CalendarPart, Placed, Popup, text_font};

impl Painter<'_> {
    /// The items of an open menu or select, or of the menu after a right click.
    pub(super) fn popup(&mut self, popup: &Popup) {
        self.ui.menu(popup.rect.into());
        if let Some(calendar) = &popup.calendar {
            return self.calendar(popup, calendar);
        }
        for line in popup.card.iter().flat_map(|card| &card.lines) {
            let theme = self.ui.theme;
            let ink = if line.style == TextStyle::Dim { theme.dim } else { theme.menu.ink };
            let font = text_font(theme, line.style);
            self.ui.canvas.label(line.rect.into(), &line.words, font, ink, 0.0);
        }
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

    /// The days of a month, and the buttons around them.
    fn calendar(&mut self, popup: &Popup, calendar: &CalendarPart) {
        let (month, place) = &calendar.month;
        self.ui.calendar_words((*place).into(), month, true);
        for (name, place) in &calendar.weekdays {
            self.ui.calendar_words((*place).into(), name, false);
        }
        for (index, item) in popup.items.iter().enumerate() {
            let on = popup.highlighted == Some(index);
            let rect = item.rect.into();
            match &item.does {
                Does::Day(day) if item.label.parse::<u8>().is_ok() => {
                    let day = Date::read(day);
                    let look = DayLook {
                        is_chosen: day.is_some() && day == calendar.chosen,
                        on,
                        is_today: day.is_some() && day == calendar.today,
                        is_beside: day.is_some_and(|day| day.first_of_month() != calendar.first),
                        off: false,
                    };
                    self.ui.calendar_day(rect, &item.label, look);
                }
                Does::Day(_) => {
                    let state = if on { State::Hover } else { State::Normal };
                    self.ui.button(rect, &item.label, None, Kind::Plain, state);
                }
                // One of the buttons for other months.
                _ if item.label.is_empty() => {
                    let state = match (item.can_choose(), on) {
                        (false, _) => State::Off,
                        (_, true) => State::Hover,
                        _ => State::Normal,
                    };
                    let icons =
                        ["chevrons-left", "chevron-left", "chevron-right", "chevrons-right"];
                    self.ui.tool(rect, icons[index.min(3)], state);
                }
                _ => {
                    let look = DayLook { off: true, ..DayLook::default() };
                    self.ui.calendar_day(rect, &item.label, look);
                }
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

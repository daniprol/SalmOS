//! The keys in an open calendar, typing a day, and what choosing one does.

use os_core::{Date, Interaction, Message, UiNode};

use super::{Controller, Key, Scene, find, message};
use crate::ui::context_menu::Does;
use crate::ui::layout::Popup;
use crate::ui::layout::calendar::{Range, day_of, typed_day};

/// Longer than any day in words.
const MOST_LETTERS: usize = 32;

impl Controller {
    /// `None` when no calendar is open.
    pub(super) fn calendar_key(&mut self, key: Key, scene: Scene) -> Option<Option<Message>> {
        let popup = scene.layout.popup.as_ref().filter(|popup| popup.calendar.is_some())?;
        let field = find::node(scene.desktop, &popup.owner)?;
        let day = day_of(field, &self.view);
        let next = match key {
            Key::Left => day.plus_days(-1),
            Key::Right => day.plus_days(1),
            Key::Up => day.plus_days(-7),
            Key::Down => day.plus_days(7),
            Key::PageUp => day.plus_months(-1),
            Key::PageDown => day.plus_months(1),
            Key::Home => day.first_of_month(),
            Key::End => day.first_of_month().plus_months(1).plus_days(-1),
            Key::Backspace if !self.view.typed_day.is_empty() => {
                self.view.typed_day.pop();
                return Some(None);
            }
            Key::Enter if !self.view.typed_day.is_empty() => {
                // Stays open with what isn't a day yet, so that the person can go on.
                let is_day = typed_day(field, &self.view).is_some();
                return Some(is_day.then(|| self.finish_typed_day(scene)).flatten());
            }
            Key::Tab => return Some(self.finish_typed_day(scene)),
            Key::Backspace | Key::Delete => {
                let empty = self.choose_day("", popup, scene);
                self.close_popup();
                return Some(empty);
            }
            Key::Enter => {
                let index = popup.highlighted?;
                return Some(self.choose_in_popup(popup, index, scene));
            }
            Key::Escape => {
                self.close_popup();
                return Some(None);
            }
            _ => return Some(None),
        };
        self.view.day = Some(Range::of(field).nearest(next));
        self.view.popup_item = None;
        self.view.typed_day.clear();
        Some(None)
    }

    /// `None` when the letters are not for a date field. The first one also opens its calendar.
    pub(super) fn text_for_calendar(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        if self.view.has_popup() {
            scene.layout.popup.as_ref()?.calendar.as_ref()?;
        } else {
            let field = self.view.focus.as_ref()?;
            let UiNode::DateInput { .. } = find::node(scene.desktop, field)? else { return None };
        }
        // The space bar alone opens the calendar or chooses a day.
        if text == " " && self.view.typed_day.is_empty() {
            return None;
        }
        if self.view.open.is_none() {
            self.view.open = self.view.focus.clone();
        }
        let room = MOST_LETTERS.saturating_sub(self.view.typed_day.chars().count());
        let letters = text.chars().filter(|letter| !letter.is_control());
        self.view.typed_day.extend(letters.take(room));
        self.view.popup_item = None;
        Some(Vec::new())
    }

    /// The person goes on elsewhere, or is done: a typed day counts, and the calendar closes.
    pub(super) fn finish_typed_day(&mut self, scene: Scene) -> Option<Message> {
        let popup = scene.layout.popup.as_ref().filter(|popup| popup.calendar.is_some());
        let chosen = popup.and_then(|popup| {
            let day = typed_day(find::node(scene.desktop, &popup.owner)?, &self.view)?;
            self.choose_day(&day.to_string(), popup, scene)
        });
        self.close_popup();
        chosen
    }

    /// Does what an item says and closes the popup, except for the buttons that lead to other months.
    pub(super) fn choose_in_popup(
        &mut self,
        popup: &Popup,
        index: usize,
        scene: Scene,
    ) -> Option<Message> {
        if let Some(Does::Month(months)) = popup.items.get(index).map(|item| &item.does) {
            let field = find::node(scene.desktop, &popup.owner)?;
            let day = day_of(field, &self.view).plus_months(*months);
            self.view.day = Some(Range::of(field).nearest(day));
            self.view.typed_day.clear();
            return None;
        }
        let chosen = self.choose(popup, index, scene);
        self.close_popup();
        chosen
    }

    /// The app hears only of another day.
    pub(super) fn choose_day(&self, day: &str, popup: &Popup, scene: Scene) -> Option<Message> {
        let UiNode::DateInput { value, .. } = find::node(scene.desktop, &popup.owner)? else {
            return None;
        };
        let is_day = day.is_empty() || Date::read(day).is_some();
        let is_new = is_day && value != day;
        is_new.then(|| message(scene.desktop, &popup.owner, Interaction::Type(day.into())))
    }
}

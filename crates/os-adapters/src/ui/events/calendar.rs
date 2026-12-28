//! The keys in an open calendar, and what choosing a day does.

use os_core::{Date, Interaction, Message, UiNode};

use super::{Controller, Key, Scene, find, message};
use crate::ui::context_menu::Does;
use crate::ui::layout::Popup;
use crate::ui::layout::calendar::{Range, day_of};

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
            Key::Backspace | Key::Delete => {
                let empty = self.choose_day("", popup, scene);
                self.close_popup();
                return Some(empty);
            }
            Key::Enter => {
                let index = popup.highlighted?;
                return Some(self.choose_in_popup(popup, index, scene));
            }
            Key::Escape | Key::Tab => {
                self.close_popup();
                return Some(None);
            }
            _ => return Some(None),
        };
        self.view.day = Some(Range::of(field).nearest(next));
        self.view.popup_item = None;
        Some(None)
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

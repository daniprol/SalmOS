//! The keys of the items in a menu, while the menu is closed: Delete in a list of files, for example.
//! They are for what has the keyboard, or else for the front window.

use os_core::{Keys, Message, UiNode};

use super::context::message_of_item;
use super::key::keys;
use super::{Controller, Key, Mods, Scene, find};
use crate::ui::context_menu::{can_choose, is_text, keys_of, menu_of};
use crate::ui::view_state::DESKTOP;

/// Such as `f3`.
fn is_never_text(key: &str) -> bool {
    key == "escape"
        || key.len() > 1 && key.strip_prefix('f').is_some_and(|number| number.parse::<u8>().is_ok())
}

impl Controller {
    pub(super) fn item_key(&self, key: Key, mods: Mods, scene: Scene) -> Option<Message> {
        self.press_item(&keys(key, mods), scene)
    }

    /// A letter without Ctrl is a text.
    pub(super) fn item_text(&self, text: &str, scene: Scene) -> Option<Message> {
        let mut letters = text.chars();
        let letter = letters.next().filter(|_| letters.as_str().is_empty())?;
        let key = Key::Char(letter).name();
        let plain = Keys { key, ..Keys::default() };
        // On some keyboards signs such as `?` need Shift, and nobody writes that.
        let is_capital = letter.is_uppercase();
        let shifted = Keys { shift: true, ..plain.clone() };
        self.press_item(if is_capital { &shifted } else { &plain }, scene)
    }

    /// These keys belong to the widget with the keyboard, also when an item has them.
    pub(super) fn is_for_widget(&self, key: Key, mods: Mods) -> bool {
        let moves = matches!(
            key,
            Key::Enter
                | Key::Up
                | Key::Down
                | Key::Left
                | Key::Right
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown
        );
        let is_plain = !mods.ctrl && !mods.alt && !mods.meta;
        moves && is_plain && self.view.focus.is_some()
    }

    fn press_item(&self, pressed: &Keys, scene: Scene) -> Option<Message> {
        let desktop = scene.desktop;
        let is_command = pressed.ctrl || pressed.alt || pressed.meta || is_never_text(&pressed.key);
        let front = desktop.focused.as_deref().unwrap_or_default();
        let (window, widget) = match &self.view.focus {
            Some(focus) if focus.window == DESKTOP => return None,
            Some(focus) => {
                let node = find::node(desktop, focus);
                // The picture of a page and a terminal have their own keys, and in a text a letter is a letter.
                let is_other = |it: &UiNode| match it {
                    UiNode::BitmapBox { .. } | UiNode::Terminal { .. } => true,
                    it => is_text(it) && !is_command,
                };
                if node.is_some_and(is_other) {
                    return None;
                }
                (focus.window.clone(), Some(focus.widget.clone()))
            }
            None => (front.into(), self.list_with_menu(front, scene).map(|list| list.widget)),
        };
        let own = widget.and_then(|widget| menu_of(desktop, &window, &widget));
        let menus = own.into_iter().chain(menu_of(desktop, &window, ""));
        let mut items = menus.flat_map(|menu| &menu.items).filter(|item| can_choose(item));
        let item = items.find(|item| keys_of(item).any(|keys| keys == *pressed))?;
        Some(message_of_item(&window, &item.id))
    }
}

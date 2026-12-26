//! A conversation: selecting and copying what was said, clicks on names and addresses, and the keys of
//! the line below it.

use os_core::{Interaction, Message, UiNode};

use super::mouse::Grab;
use super::typing::caret_at_end;
use super::{Controller, Key, Mods, Scene, find, message};
use crate::ui::layout::{ChatPart, ChatTarget, Parts};
use crate::ui::view_state::{Selected, WidgetKey};

impl Controller {
    /// The keys that mean something else below a conversation than in other inputs. `None` for all
    /// others.
    pub(super) fn conversation_key(
        &mut self,
        key: Key,
        mods: Mods,
        scene: Scene,
    ) -> Option<Vec<Message>> {
        let selected = self.view.selected.clone();
        let selected = selected.filter(|it| part_of(scene, &it.key).is_some() && it.from != it.to);
        let has_own_selection = self.view.caret.position != self.view.caret.anchor;
        match key {
            Key::Char('c') if mods.ctrl && !has_own_selection => {
                let part = part_of(scene, &selected?.key)?;
                self.clipboard = part.text[part.selection.clone()].trim_end().to_string();
                return Some(Vec::new());
            }
            Key::Escape if selected.is_some() => {
                self.view.selected = None;
                return Some(Vec::new());
            }
            _ => {}
        }
        let line = self.view.focus.clone()?;
        let UiNode::Input { keys: true, value, .. } = find::node(scene.desktop, &line)? else {
            return None;
        };
        let press = match key {
            Key::Up => "up",
            Key::Down => "down",
            // In an empty line it goes to the next widget, as everywhere.
            Key::Tab if !mods.shift && !value.is_empty() => "tab",
            Key::PageUp | Key::PageDown => {
                let log = find::chat_log(find::window(scene.desktop, &line.window)?)?;
                let log = WidgetKey::new(&line.window, log);
                let area = part_of(scene, &log)?.scroll.as_ref()?;
                let page = area.view.h * 4 / 5;
                let by = if key == Key::PageUp { -page } else { page };
                self.scroll_to(log, area.offset + by, scene);
                return Some(Vec::new());
            }
            _ => return None,
        };
        self.view.caret = caret_at_end();
        Some(vec![message(scene.desktop, &line, Interaction::Key(press))])
    }

    /// Starts a selection. The line below keeps the keyboard.
    pub(super) fn press_in_chat_log(
        &mut self,
        key: WidgetKey,
        at: usize,
        is_double: bool,
        mods: Mods,
        scene: Scene,
    ) {
        let Some(part) = part_of(scene, &key) else { return };
        self.view.focus.take_if(|focus| focus.window != key.window);
        let before = self.view.selected.take().filter(|it| mods.shift && it.key == key);
        let word = part.word_at(at);
        let (from, to) = match before {
            Some(before) => (before.from, at),
            None if is_double => (word.start, word.end),
            None => (at, at),
        };
        self.view.selected = Some(Selected { key: key.clone(), from, to });
        self.hold(Grab::ChatLog(key));
    }

    /// The button was let go where it was pressed: a click on a name or an address.
    pub(super) fn click_in_chat_log(&mut self, key: &WidgetKey, scene: Scene) -> Option<Message> {
        if self.view.selected.as_ref().is_some_and(|it| it.from != it.to) {
            return None;
        }
        self.view.selected = None;
        let UiNode::ChatLog { lines, .. } = find::node(scene.desktop, key)? else { return None };
        let (x, y) = self.mouse;
        let interaction = match part_of(scene, key)?.target_at(lines, x, y)? {
            ChatTarget::Who(name) => Interaction::Who(name),
            ChatTarget::Link(address) => Interaction::Link(address),
        };
        Some(message(scene.desktop, key, interaction))
    }
}

pub(super) fn part_of<'s>(scene: Scene<'s>, key: &WidgetKey) -> Option<&'s ChatPart> {
    match &find::placed(scene.layout, key)?.parts {
        Parts::ChatLog(part) => Some(part),
        _ => None,
    }
}

//! The commands that use the keyboard and the mouse of this screen, exactly as in the window. With
//! them a script can open the agent box, menus and tooltips, which are not in the tree.

use os_adapters::ui::events::{Input, Key, Mods};
use os_core::{OsError, UiNode};
use os_engine::desktop::BAR_ID;

use super::commands::{Answer, first_word, news, text};
use super::{Headless, NEWS};

impl Headless {
    pub(super) fn key(&mut self, name: &str) -> Answer {
        let input = read_key(name).ok_or_else(|| format!("there is no key `{name}`"))?;
        self.use_hands([input])
    }

    pub(super) fn write(&mut self, words: &str) -> Answer {
        self.use_hands(words.chars().map(|letter| Input::Text(letter.into())))
    }

    pub(super) fn mouse(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        self.use_hands([Input::MouseMove { x, y }])
    }

    pub(super) fn mouse_click(&mut self, place: &str) -> Answer {
        let (x, y) = self.find_place(place)?;
        let mods = Mods::default();
        self.use_hands([
            Input::MouseMove { x, y },
            Input::MouseDown { x, y, mods },
            Input::MouseUp { x, y },
        ])
    }

    /// Each input sees what the ones before it did.
    fn use_hands(&mut self, inputs: impl IntoIterator<Item = Input>) -> Answer {
        let known = news(&self.runtime.desktop());
        for input in inputs {
            for mut message in self.look()?.input(input) {
                message.actor = self.actor.clone();
                match self.runtime.dispatch(message) {
                    // As in the window: an undo with an empty history does nothing.
                    Ok(()) | Err(OsError::Invalid(_) | OsError::UnknownWindow(_)) => {}
                    Err(error) => return Err(text(error)),
                }
            }
            if let Some(words) = self.renderer.controller.new_search() {
                self.runtime.search(&words);
            }
            self.settle_for(NEWS).map_err(text)?;
        }
        self.outcome(&known)
    }

    /// `<window> <widget>` or `<x> <y>`.
    fn find_place(&mut self, place: &str) -> Result<(i32, i32), String> {
        let (first, second) = first_word(place);
        if let (Ok(x), Ok(y)) = (first.parse(), second.parse()) {
            return Ok((x, y));
        }
        // On the screen the taskbar and the icons have no window.
        let is_icon = |icon: &UiNode| icon.id() == Some(second);
        let desktop = self.runtime.desktop();
        let window = if first == BAR_ID || desktop.icons.iter().any(is_icon) { "" } else { first };
        let place = self.look()?.place_of(window, second);
        place.ok_or_else(|| format!("`{place:?}` is not on the screen", place = [first, second]))
    }
}

/// Such as `enter`, `ctrl+k` or `shift+tab`.
fn read_key(name: &str) -> Option<Input> {
    let mut mods = Mods::default();
    let mut parts: Vec<&str> = name.split('+').collect();
    let last = parts.pop()?.to_lowercase();
    for part in parts {
        match part.to_lowercase().as_str() {
            "ctrl" | "cmd" => mods.ctrl = true,
            "shift" => mods.shift = true,
            "alt" => mods.alt = true,
            _ => return None,
        }
    }
    let key = match last.as_str() {
        "enter" => Key::Enter,
        "escape" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "f6" => Key::F6,
        "f10" => Key::F10,
        "space" => return Some(Input::Text(" ".into())),
        letter if mods.ctrl && letter.chars().count() == 1 => Key::Char(letter.chars().next()?),
        _ => return None,
    };
    Some(Input::Key { key, mods })
}

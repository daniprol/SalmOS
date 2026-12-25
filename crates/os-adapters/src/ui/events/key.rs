//! The keys of a keyboard, and their names in the settings, such as `ctrl+shift+d`.

use os_core::Keys;

use super::Input;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Menu,
    /// `F(6)` is F6.
    F(u8),
    /// A small letter or another character, pressed together with Ctrl, Alt or the Windows key.
    /// Without them it is [`Input::Text`].
    Char(char),
}

/// The names of all keys but the F keys and the characters.
const NAMES: [(Key, &str); 17] = [
    (Key::Enter, "enter"),
    (Key::Escape, "escape"),
    (Key::Tab, "tab"),
    (Key::Backspace, "backspace"),
    (Key::Delete, "delete"),
    (Key::Left, "left"),
    (Key::Right, "right"),
    (Key::Up, "up"),
    (Key::Down, "down"),
    (Key::Home, "home"),
    (Key::End, "end"),
    (Key::PageUp, "pageup"),
    (Key::PageDown, "pagedown"),
    (Key::Insert, "insert"),
    (Key::Menu, "menu"),
    (Key::Char(' '), "space"),
    (Key::Char('+'), "plus"),
];

impl Key {
    pub fn name(self) -> String {
        match (NAMES.iter().find(|(key, _)| *key == self), self) {
            (Some((_, name)), _) => name.to_string(),
            (None, Key::F(number)) => format!("f{number}"),
            (None, Key::Char(letter)) => letter.to_lowercase().to_string(),
            (None, _) => String::new(),
        }
    }

    fn from_name(name: &str) -> Option<Key> {
        if let Some((key, _)) = NAMES.iter().find(|(_, known)| *known == name) {
            return Some(*key);
        }
        let mut letters = name.chars();
        match (letters.next()?, letters.as_str()) {
            (letter, "") => Some(Key::Char(letter)),
            ('f', number) => number.parse().ok().map(Key::F),
            _ => None,
        }
    }
}

/// The keys that are held down. `ctrl` is also Cmd on a Mac.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// The Windows key.
    pub meta: bool,
}

/// The keys as the settings have them.
pub fn keys(key: Key, mods: Mods) -> Keys {
    let Mods { ctrl, shift, alt, meta } = mods;
    Keys { ctrl, alt, shift, meta, key: key.name() }
}

/// What the person does when they press these keys. A key that only types is a text.
pub fn press(keys: &Keys) -> Option<Input> {
    let mods = Mods { ctrl: keys.ctrl, shift: keys.shift, alt: keys.alt, meta: keys.meta };
    let key = Key::from_name(&keys.key)?;
    Some(match key {
        Key::Char(letter) if !(mods.ctrl || mods.alt || mods.meta) => {
            Input::Text(letter.to_string())
        }
        key => Input::Key { key, mods },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_the_names_that_the_settings_use() {
        for text in ["ctrl+shift+d", "alt+left", "f11", "ctrl+plus", "ctrl+space", "super+pageup"] {
            let known: Keys = text.parse().unwrap();
            let Some(Input::Key { key, mods }) = press(&known) else { panic!("{text}") };
            assert_eq!(keys(key, mods), known);
        }
        assert_eq!(press(&"space".parse().unwrap()), Some(Input::Text(" ".into())));
        for shortcut in os_core::Shortcuts::default().0 {
            assert!(shortcut.keys.iter().all(|keys| press(keys).is_some()), "{shortcut:?}");
        }
    }
}

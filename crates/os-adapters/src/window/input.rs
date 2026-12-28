//! From winit's events to the [`Input`] that the controller understands.

use winit::event::{Ime, MouseButton, MouseScrollDelta};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};

use crate::ui::events::{Input, Key, Mods};

/// How many logical pixels one notch of a mouse wheel scrolls: three lines of text.
const NOTCH: f64 = 33.0;

const IS_MAC: bool = cfg!(target_os = "macos");

/// Cmd does on a Mac what Ctrl does elsewhere. Ctrl does it there too, because everybody stops a
/// command with Ctrl+C.
pub fn mods(state: ModifiersState) -> Mods {
    Mods {
        ctrl: state.control_key() || IS_MAC && state.super_key(),
        shift: state.shift_key(),
        alt: state.alt_key(),
        meta: !IS_MAC && state.super_key(),
    }
}

/// On a Mac, Ctrl and a click are the same as the right button.
pub fn is_right_click(button: MouseButton, held: ModifiersState) -> bool {
    match button {
        MouseButton::Right => true,
        MouseButton::Left => IS_MAC && held.control_key(),
        _ => false,
    }
}

/// A key that was pressed or that repeats. `text` is what it types in the person's keyboard
/// layout.
pub fn key(key: &WinitKey, text: Option<&str>, mods: Mods, repeats: bool) -> Option<Input> {
    if let WinitKey::Named(name) = key
        && let Some(key) = named(*name)
    {
        // Whoever holds down F11 a little too long wants full screen only once.
        let is_unwanted = repeats && matches!(key, Key::F(_));
        return (!is_unwanted).then_some(Input::Key { key, mods });
    }
    // Windows reports AltGr, which types characters such as @, as Ctrl and Alt together. On a Mac,
    // Option types characters too.
    let is_text = if IS_MAC { !mods.ctrl || mods.alt } else { mods.ctrl == mods.alt && !mods.meta };
    if is_text {
        return text.map(|text| Input::Text(text.into()));
    }
    let letter = match key {
        WinitKey::Character(text) => text.chars().next()?.to_lowercase().next()?,
        WinitKey::Named(NamedKey::Space) => ' ',
        _ => return None,
    };
    Some(Input::Key { key: Key::Char(letter), mods })
}

/// The keys that never type anything.
fn named(name: NamedKey) -> Option<Key> {
    Some(match name {
        NamedKey::Enter => Key::Enter,
        NamedKey::Escape => Key::Escape,
        NamedKey::Tab => Key::Tab,
        NamedKey::Backspace => Key::Backspace,
        NamedKey::Delete => Key::Delete,
        NamedKey::ArrowLeft => Key::Left,
        NamedKey::ArrowRight => Key::Right,
        NamedKey::ArrowUp => Key::Up,
        NamedKey::ArrowDown => Key::Down,
        NamedKey::Home => Key::Home,
        NamedKey::End => Key::End,
        NamedKey::PageUp => Key::PageUp,
        NamedKey::PageDown => Key::PageDown,
        NamedKey::Insert => Key::Insert,
        NamedKey::ContextMenu => Key::Menu,
        NamedKey::F1 => Key::F(1),
        NamedKey::F2 => Key::F(2),
        NamedKey::F3 => Key::F(3),
        NamedKey::F4 => Key::F(4),
        NamedKey::F5 => Key::F(5),
        NamedKey::F6 => Key::F(6),
        NamedKey::F7 => Key::F(7),
        NamedKey::F8 => Key::F(8),
        NamedKey::F9 => Key::F(9),
        NamedKey::F10 => Key::F(10),
        NamedKey::F11 => Key::F(11),
        NamedKey::F12 => Key::F(12),
        _ => return None,
    })
}

/// Text from an input method, for example for Japanese or for an accent from two keys.
pub fn composed(ime: Ime) -> Option<Input> {
    match ime {
        Ime::Commit(text) => Some(Input::Text(text)),
        Ime::Preedit(text, _) => Some(Input::Composing(text)),
        Ime::Disabled => Some(Input::Composing(String::new())),
        Ime::Enabled => None,
    }
}

/// How far to scroll, in logical pixels. Positive is down.
pub fn wheel(delta: MouseScrollDelta, scale: f64) -> f64 {
    match delta {
        MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * NOTCH,
        MouseScrollDelta::PixelDelta(position) => -position.y / scale,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { ctrl: false, shift: false, alt: false, meta: false };

    fn letter(letter: &str, mods: Mods) -> Option<Input> {
        key(&WinitKey::Character(letter.into()), Some(letter), mods, false)
    }

    #[test]
    fn letters_are_text_unless_ctrl_or_alt_is_held() {
        assert_eq!(letter("ñ", NONE), Some(Input::Text("ñ".into())));
        let mods = Mods { ctrl: true, shift: true, ..NONE };
        assert_eq!(letter("Z", mods), Some(Input::Key { key: Key::Char('z'), mods }));
        let alt_gr = Mods { ctrl: true, alt: true, ..NONE };
        assert_eq!(letter("@", alt_gr), Some(Input::Text("@".into())));
        let alt = Mods { alt: true, ..NONE };
        let expected = if IS_MAC {
            Input::Text("n".into())
        } else {
            Input::Key { key: Key::Char('n'), mods: alt }
        };
        assert_eq!(letter("n", alt), Some(expected));
    }

    #[test]
    fn named_keys_win_over_the_text_they_type_and_space_is_text() {
        let press = |name, text, mods| key(&WinitKey::Named(name), text, mods, false);
        let enter = press(NamedKey::Enter, Some("\r"), NONE);
        assert_eq!(enter, Some(Input::Key { key: Key::Enter, mods: NONE }));
        assert_eq!(press(NamedKey::Space, Some(" "), NONE), Some(Input::Text(" ".into())));
        let ctrl = Mods { ctrl: true, ..NONE };
        let expected = Input::Key { key: Key::Char(' '), mods: ctrl };
        assert_eq!(press(NamedKey::Space, Some(" "), ctrl), Some(expected));
        assert_eq!(press(NamedKey::Shift, None, NONE), None);
    }

    #[test]
    fn the_right_button_opens_menus_and_on_a_mac_ctrl_does_too() {
        assert!(is_right_click(MouseButton::Right, ModifiersState::empty()));
        assert!(!is_right_click(MouseButton::Left, ModifiersState::empty()));
        assert_eq!(is_right_click(MouseButton::Left, ModifiersState::CONTROL), IS_MAC);
    }

    #[test]
    fn a_function_key_that_is_held_down_counts_once() {
        let f11 = |repeats| key(&WinitKey::Named(NamedKey::F11), None, NONE, repeats);
        assert_eq!(f11(false), Some(Input::Key { key: Key::F(11), mods: NONE }));
        assert_eq!(f11(true), None);
    }
}

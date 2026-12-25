//! From winit's events to the [`Input`] that the controller understands.

use winit::event::{Ime, MouseScrollDelta};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey};

use crate::ui::events::{Input, Key, Mods};

/// How many logical pixels one notch of a mouse wheel scrolls: three lines of text.
const NOTCH: f64 = 33.0;

/// Cmd does on a Mac what Ctrl does elsewhere. Ctrl does it there too, because everybody stops a
/// command with Ctrl+C.
pub fn mods(state: ModifiersState) -> Mods {
    let ctrl = state.control_key() || cfg!(target_os = "macos") && state.super_key();
    Mods { ctrl, shift: state.shift_key(), alt: state.alt_key() }
}

/// A key that was pressed or that repeats. `text` is what it types in the person's keyboard
/// layout.
pub fn key(key: &WinitKey, text: Option<&str>, mods: Mods) -> Option<Input> {
    let named = match key {
        WinitKey::Named(NamedKey::Enter) => Some(Key::Enter),
        WinitKey::Named(NamedKey::Escape) => Some(Key::Escape),
        WinitKey::Named(NamedKey::Tab) => Some(Key::Tab),
        WinitKey::Named(NamedKey::Backspace) => Some(Key::Backspace),
        WinitKey::Named(NamedKey::Delete) => Some(Key::Delete),
        WinitKey::Named(NamedKey::ArrowLeft) => Some(Key::Left),
        WinitKey::Named(NamedKey::ArrowRight) => Some(Key::Right),
        WinitKey::Named(NamedKey::ArrowUp) => Some(Key::Up),
        WinitKey::Named(NamedKey::ArrowDown) => Some(Key::Down),
        WinitKey::Named(NamedKey::Home) => Some(Key::Home),
        WinitKey::Named(NamedKey::End) => Some(Key::End),
        WinitKey::Named(NamedKey::PageUp) => Some(Key::PageUp),
        WinitKey::Named(NamedKey::PageDown) => Some(Key::PageDown),
        WinitKey::Named(NamedKey::F6) => Some(Key::F6),
        WinitKey::Named(NamedKey::F10) => Some(Key::F10),
        _ => None,
    };
    // Windows reports AltGr, which types characters such as @, as Ctrl and Alt together.
    if named.is_none() && mods.ctrl && !mods.alt {
        let WinitKey::Character(letter) = key else { return None };
        let letter = letter.chars().next()?.to_ascii_lowercase();
        return Some(Input::Key { key: Key::Char(letter), mods });
    }
    // On a Mac, Option types characters too. Elsewhere Alt with a letter is a shortcut.
    let is_text = !mods.alt || mods.ctrl || cfg!(target_os = "macos");
    match named {
        Some(key) => Some(Input::Key { key, mods }),
        None => text.filter(|_| is_text).map(|text| Input::Text(text.into())),
    }
}

/// Text from an input method, for example for Japanese or for an accent from two keys.
pub fn composed(ime: Ime) -> Option<Input> {
    match ime {
        Ime::Commit(text) => Some(Input::Text(text)),
        _ => None,
    }
}

/// How far to scroll, in logical pixels. Positive is down.
pub fn wheel(delta: MouseScrollDelta, scale: u32) -> f64 {
    match delta {
        MouseScrollDelta::LineDelta(_, lines) => -f64::from(lines) * NOTCH,
        MouseScrollDelta::PixelDelta(position) => -position.y / f64::from(scale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { ctrl: false, shift: false, alt: false };

    fn letter(letter: &str, mods: Mods) -> Option<Input> {
        key(&WinitKey::Character(letter.into()), Some(letter), mods)
    }

    #[test]
    fn letters_are_text_unless_ctrl_is_held() {
        assert_eq!(letter("ñ", NONE), Some(Input::Text("ñ".into())));
        let mods = Mods { ctrl: true, shift: true, alt: false };
        assert_eq!(letter("Z", mods), Some(Input::Key { key: Key::Char('z'), mods }));
        let alt_gr = Mods { ctrl: true, shift: false, alt: true };
        assert_eq!(letter("@", alt_gr), Some(Input::Text("@".into())));
    }

    #[test]
    fn named_keys_win_over_the_text_they_type_and_space_is_text() {
        let enter = key(&WinitKey::Named(NamedKey::Enter), Some("\r"), NONE);
        assert_eq!(enter, Some(Input::Key { key: Key::Enter, mods: NONE }));
        let space = key(&WinitKey::Named(NamedKey::Space), Some(" "), NONE);
        assert_eq!(space, Some(Input::Text(" ".into())));
        assert_eq!(key(&WinitKey::Named(NamedKey::Shift), None, NONE), None);
    }
}

//! New keys for a shortcut: a button in the settings waits, and the next keys that the person presses
//! go to its app instead of doing what they usually do.

use os_core::{Interaction, Keys, Message};

use super::{Controller, Key, Mods, Scene, key, message};

impl Controller {
    /// `None` when no button waits for keys.
    pub(super) fn record(&mut self, key: Key, mods: Mods, scene: Scene) -> Option<Vec<Message>> {
        let button = self.view.recording.take()?;
        let is_alone = mods == Mods::default();
        let keys = match key {
            Key::Escape if is_alone => return Some(Vec::new()),
            // No keys any more.
            Key::Backspace if is_alone => String::new(),
            _ => key::keys(key, mods).to_string(),
        };
        Some(vec![message(scene.desktop, &button, Interaction::Keys(keys))])
    }

    /// A letter alone can't be a shortcut. The app says so.
    pub(super) fn record_text(&mut self, text: &str, scene: Scene) -> Option<Vec<Message>> {
        let button = self.view.recording.take()?;
        let letter = text.chars().next().unwrap_or(' ');
        let keys = Keys { key: Key::Char(letter).name(), ..Keys::default() };
        Some(vec![message(scene.desktop, &button, Interaction::Keys(keys.to_string()))])
    }
}

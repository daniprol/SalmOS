//! An input for a key, such as the one of an agent's service.
//!
//! What is typed there stays here until Enter, or a click on the main button of the window: it is in no message, in no desktop and not in the
//! clipboard. The screen shows a star for each letter.

use os_core::{ButtonKind, Desktop, Interaction, Message, UiNode};

use super::{Controller, Scene, find, message};
use crate::ui::view_state::WidgetKey;

impl Controller {
    /// The desktop with stars for the key that is being typed. The key is forgotten when the focus
    /// goes somewhere else.
    pub(super) fn with_stars(&mut self, desktop: &Desktop) -> Option<Desktop> {
        let (key, text) = self.secret.as_ref()?;
        let is_there = matches!(find::node(desktop, key), Some(UiNode::Input { secret: true, .. }));
        if self.view.focus.as_ref() != Some(key) || !is_there {
            self.secret = None;
            return None;
        }
        let mut mine = desktop.clone();
        let mut windows = mine.windows.iter_mut();
        let window = windows.find(|window| window.id() == Some(&key.window))?;
        *find::input_value(window, &key.widget)? = "*".repeat(text.len());
        Some(mine)
    }

    /// Whoever types a key and then clicks on Connect wants both, so this is the Enter that they left out. Other
    /// buttons, such as Cancel, forget the key.
    pub(super) fn hand_in_secret(&mut self, button: &WidgetKey, scene: Scene) -> Option<Message> {
        let is_main = matches!(
            find::node(scene.desktop, button),
            Some(UiNode::Button { kind: ButtonKind::Primary, disabled: false, .. })
        );
        let is_for_it = |key: &WidgetKey| {
            is_main && key.window == button.window && self.view.focus.as_ref() == Some(key)
        };
        let (key, text) = self.secret.take_if(|(key, text)| is_for_it(key) && !text.is_empty())?;
        Some(message(scene.desktop, &key, Interaction::Submit(text)))
    }

    /// What was typed in this input so far.
    pub(super) fn secret_in(&self, key: &WidgetKey) -> String {
        let secret = self.secret.as_ref().filter(|(its_key, _)| its_key == key);
        secret.map(|(_, text)| text.clone()).unwrap_or_default()
    }
}

//! An input for a key, such as the one of an agent's service.
//!
//! What is typed there stays here until Enter: it is in no message, in no desktop and not in the
//! clipboard. The screen shows a star for each letter.

use os_core::{Desktop, UiNode};

use super::{Controller, find};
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

    /// What was typed in this input so far.
    pub(super) fn secret_in(&self, key: &WidgetKey) -> String {
        let secret = self.secret.as_ref().filter(|(its_key, _)| its_key == key);
        secret.map(|(_, text)| text.clone()).unwrap_or_default()
    }
}

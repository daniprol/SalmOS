//! What Mail and SalmIRC share, because both are private apps: see [`os_core::App::is_private`].
//!
//! A private app shows what other people wrote, so it looks closely at who sends it a message. Its
//! `update` gives each message to a method of the model for whoever sent it:
//!
//! - `take_from_os`: only the OS brings letters and lines. Anybody else could put words into the
//!   mouth of people.
//! - `take_from_agent`: an agent can only send the messages in `agent::FOR_AGENTS`.
//! - `take_from_person`: the person at this computer, and a guest where the app lets them.
//! - [`only_the_owner`]: what a guest gets when the page is only for the person, such as a password.
//!
//! No code of an agent can change a private app, because it would see every word. And its
//! [`empty_snapshot`] keeps nothing of it in the history.

use os_core::{AppState, Command, SystemInfo, tr};
use serde_json::json;

/// What a private app reads from the OS whenever something changes there.
#[derive(Default)]
pub struct FromOs {
    /// The names of the passwords that are kept.
    pub secrets: Vec<String>,
    /// Where the passwords are kept, in words for people.
    pub keys_go_to: String,
    /// There is an agent to ask.
    pub has_brain: bool,
    /// The window is only a button on the taskbar now.
    pub is_minimized: bool,
    /// The window is the one that the person looks at.
    pub is_front: bool,
}

impl FromOs {
    /// `title` finds the window of the app. There is one at most, but its id can have a number.
    pub fn observe(&mut self, system: &SystemInfo, title: &str) {
        self.secrets.clone_from(&system.secrets);
        self.has_brain = system.agent.is_some();
        // Without an agent setup, the place stays what it was.
        if let Some(setup) = &system.agent_setup {
            self.keys_go_to.clone_from(&setup.keys_go_to);
        }
        let mut is_minimized = false;
        let mut is_front = false;
        for window in &system.windows {
            if window.title != title {
                continue;
            }
            if window.minimized {
                is_minimized = true;
            } else if window.focused {
                is_front = true;
            }
        }
        (self.is_minimized, self.is_front) = (is_minimized, is_front);
    }
}

/// The answer to a guest who wants what only the person at this computer may do.
pub fn only_the_owner() -> Vec<Command> {
    vec![Command::ReportError { error: tr("Only the person at this computer can do that").into() }]
}

/// Nothing of what people wrote goes into the history, so the window begins empty after a new start.
pub fn empty_snapshot() -> AppState {
    AppState { model: json!({}), patches: Vec::new() }
}

//! What the person copies, also in other programs, while they allow the agent to see it.
//!
//! The text is only in memory. The event `os.copied` says how long it is, and nothing else, so it is
//! never in the event log. It goes to the model with a question about a suggestion and with what the
//! person asks. Guests and scheduled tasks don't get it.

use os_core::{Actor, Message, OsError};
use serde_json::json;

use super::Runtime;

/// How much of a long text the agent gets.
const MAX_CHARS: usize = 8000;
/// After this time nobody means it any more when they ask for something.
const KEPT_MS: u64 = 10 * 60 * 1000;
pub(crate) const COPIED: &str = "os.copied";

impl Runtime {
    /// Whether to look at the clipboard of this computer at all.
    pub fn watches_clipboard(&self) -> bool {
        self.settings.clipboard
    }

    /// The person copied something. The agent may offer to do something with it in the front window.
    pub fn copied(&mut self, text: &str) -> Result<(), OsError> {
        self.copied = None;
        if !self.watches_clipboard() || text.trim().is_empty() || looks_secret(text) {
            return Ok(());
        }
        let characters = text.chars().count();
        self.copied = Some(((self.clock)(), text.chars().take(MAX_CHARS).collect()));
        let window_id = self.windows.front().map(|window| window.id.clone()).unwrap_or_default();
        let payload = json!({ "characters": characters });
        let event = self.log(Message::new(Actor::System, &window_id, COPIED, payload))?;
        if !self.is_trial(&event.message.window_id) {
            self.notice(&event);
        }
        Ok(())
    }

    /// The text that the person put on the clipboard with a button of an app, once.
    pub fn text_to_copy(&mut self) -> Option<String> {
        self.to_copy.take()
    }

    /// What the agent may see of it now.
    pub(crate) fn copied_text(&self) -> Option<&str> {
        let (at_ms, text) = self.copied.as_ref()?;
        ((self.clock)() < at_ms + KEPT_MS).then_some(text)
    }
}

/// A guess: one word that mixes several kinds of characters, as passwords and keys do. A password
/// that is made of normal words looks like any other text.
fn looks_secret(text: &str) -> bool {
    let word = text.trim();
    let is_address = word.starts_with("http://") || word.starts_with("https://");
    if is_address || word.len() < 8 || word.contains(char::is_whitespace) {
        return false;
    }
    let kinds: [fn(char) -> bool; 4] = [
        char::is_lowercase,
        char::is_uppercase,
        |letter| letter.is_ascii_digit(),
        |letter| !letter.is_alphanumeric(),
    ];
    kinds.iter().filter(|kind| word.contains(**kind)).count() >= 3
}

#[cfg(test)]
mod tests {
    use super::looks_secret;

    #[test]
    fn passwords_and_keys_are_left_out() {
        for secret in ["Tr0ub4dor&3", "sk-ant-api03-abc", "ghp_16C7e42F292c", " hunter2! \n"] {
            assert!(looks_secret(secret), "{secret}");
        }
        for text in [
            "error[E0382]: borrow of moved value",
            "https://example.com/Page?id=3",
            "Tomorrow",
            "notes/ideas",
            "3.14",
        ] {
            assert!(!looks_secret(text), "{text}");
        }
    }
}

//! Takes a letter apart. Whoever wrote it may have wanted to break this, so nothing here fails or panics:
//! what can't be read is left out.

use os_core::mail::{Letter, MailHint};
use os_core::{MailFile, OsError};

/// What the engine keeps of a letter.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadLetter {
    /// Without the angle brackets. Empty when the letter has none.
    pub message_id: String,
    /// The letters that it follows, from `References` and `In-Reply-To`, the oldest first.
    pub references: Vec<String>,
    /// Without `id`, `thread`, `account`, `unread` and `starred`, which the engine knows.
    pub letter: Letter,
    /// All words, for the search. Without older letters that it quotes.
    pub text: String,
    /// The start of the text in one line, for a list.
    pub start: String,
    /// What the fixed rules see. A letter in it has the id 0.
    pub hint: Option<MailHint>,
    /// It went to many people: a newsletter, or something that a machine sends.
    pub is_bulk: bool,
    /// The address for unsubscribing with one request (RFC 8058).
    pub unsubscribe_now: Option<String>,
}

/// Reads a whole letter, or only its header lines.
pub fn read_letter(_raw: &[u8]) -> ReadLetter {
    ReadLetter::default()
}

/// The file at this position of [`Letter::files`].
pub fn read_file(_raw: &[u8], _file: usize) -> Result<MailFile, OsError> {
    Err(OsError::Invalid("not yet".into()))
}

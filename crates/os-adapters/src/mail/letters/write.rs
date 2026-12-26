//! Makes a letter from a draft, and the draft of an answer from a letter.

use os_core::mail::{Draft, MailAccount, Person, Reply};
use os_core::{MailFile, OsError};

/// A letter that is ready for the server.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outgoing {
    /// The addresses for the server. `Bcc` is only here, and not in `raw`.
    pub from: String,
    pub to: Vec<String>,
    pub raw: Vec<u8>,
}

/// The people in a line of a draft, such as `Ana <ana@a.example>, ben@b.example`. The error names the
/// part that is no address.
pub fn read_people(_line: &str) -> Result<Vec<Person>, OsError> {
    Ok(Vec::new())
}

/// `original` is the letter that the draft answers or passes on. `message_id` is without brackets.
pub fn write_letter(
    _account: &MailAccount,
    _draft: &Draft,
    _files: &[MailFile],
    _original: Option<&[u8]>,
    _at_ms: u64,
    _message_id: &str,
) -> Result<Outgoing, OsError> {
    Err(OsError::Invalid("not yet".into()))
}

/// The answer to the invitation in a letter, for its organizer.
pub fn answer_invite(
    _account: &MailAccount,
    _letter: &[u8],
    _reply: Reply,
    _at_ms: u64,
    _message_id: &str,
) -> Result<Outgoing, OsError> {
    Err(OsError::Invalid("not yet".into()))
}

/// The start of an answer: who gets it, and what about. `own` are all addresses of the person.
pub fn start_answer(_account: &MailAccount, _own: &[String], _letter: &[u8], _all: bool) -> Draft {
    Draft::default()
}

/// The start of a letter that passes another one on, with its files.
pub fn start_forward(_account: &MailAccount, _letter: &[u8]) -> (Draft, Vec<MailFile>) {
    Default::default()
}

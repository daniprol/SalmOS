//! Mail: what the app Mail and the mail engine say to each other.
//!
//! The engine is an adapter. It keeps a copy of the mail on this computer, so that reading and searching
//! need no network, and brings that copy and the servers together in the background. The app only asks it
//! for things with a [`MailAction`].
//!
//! Everything in a [`Letter`] or a [`MailRow`] was written by somebody else. It is only ever shown as
//! text, never used as the name of a message or as an instruction.

mod account;
mod action;
mod letter;

use std::sync::Arc;

pub use account::{
    AccountStatus, FolderRole, MailAccount, MailFolder, MailSecurity, MailServer, MailSignIn,
    MailState,
};
pub use action::{MailAction, MailAnswer, MailChange, MailNews, MailPlace, MailQuery, Reply};
pub use letter::{
    Draft, DraftFile, HintAction, Invite, Letter, LetterFile, LetterPart, LetterWarning,
    LetterWords, MailHint, MailRow, OriginalLink, Person, Reminder, Unsubscribe, plain_text,
};

use crate::error::OsError;

/// The way to the mail engine. These can take as long as they need, so they are called on
/// background threads. No password ever comes out of them, and no error has one in it.
///
/// When SalmOS ends and drops the last of them, letters that only wait for the seconds in which the
/// person can take them back leave at once. That takes some seconds at most.
#[derive(Clone)]
pub struct Mail {
    pub act: Arc<dyn Fn(MailAction) -> Result<MailAnswer, OsError> + Send + Sync>,
    /// Copies a file into a draft: `attach(draft, file)`. Returns the draft.
    pub attach: Arc<dyn Fn(i64, MailFile) -> Result<MailAnswer, OsError> + Send + Sync>,
    /// A file of a letter, by the id of the letter and the position in [`Letter::files`].
    pub file: Arc<dyn Fn(i64, usize) -> Result<MailFile, OsError> + Send + Sync>,
    /// Connects the accounts, and calls the function from other threads whenever something is new.
    pub start: Arc<dyn Fn(TellNews) + Send + Sync>,
    /// Whether an account is connected. The only one that answers at once.
    pub is_connected: Arc<dyn Fn() -> bool + Send + Sync>,
}

pub type TellNews = Arc<dyn Fn(MailNews) + Send + Sync>;

/// A file on its way into or out of a letter.
#[derive(Debug, Clone, PartialEq)]
pub struct MailFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The name of the password or sign-in of an account in [`crate::Secrets`].
pub fn mail_key(account: &str) -> String {
    format!("mail.{account}")
}

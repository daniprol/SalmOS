//! What can go wrong with a server of mail, and what follows from it.

use os_core::{OsError, tr};

#[derive(Debug, Clone, PartialEq)]
pub enum Trouble {
    /// There is no connection, or it broke. It is worth another try.
    Offline(String),
    /// The server doesn't take the password or the sign-in. Only the person can help.
    Refused(String),
    /// The server understood, and said no to this one thing.
    No(String),
    /// This computer has a problem.
    Here(OsError),
    /// The account was removed, or SalmOS ends.
    Stopped,
}

impl Trouble {
    pub fn into_error(self) -> OsError {
        match self {
            Trouble::Offline(text) | Trouble::Refused(text) | Trouble::No(text) => {
                OsError::Web(text)
            }
            Trouble::Here(error) => error,
            Trouble::Stopped => OsError::Web(tr("this account is not connected anymore").into()),
        }
    }

    pub fn in_words(self) -> String {
        self.into_error().to_string()
    }
}

impl From<OsError> for Trouble {
    fn from(error: OsError) -> Self {
        Trouble::Here(error)
    }
}

//! How an operation fails, with a text for people.

use thiserror::Error;

use crate::language::{tr, tr_with};
use crate::version::Version;

/// Every way an operation in SalmOS can fail.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum OsError {
    #[error("{}", tr_with("Lua error: {reason}", &[("reason", _0)]))]
    Lua(String),
    #[error("{}", tr_with("no window called `{name}`", &[("name", _0)]))]
    UnknownWindow(String),
    #[error("{}", tr_with("no app called `{name}`", &[("name", _0)]))]
    UnknownApp(String),
    #[error("{}", tr_with("not allowed: {reason}", &[("reason", _0)]))]
    Denied(String),
    #[error("{}", tr_with("invalid data: {reason}", &[("reason", _0)]))]
    Invalid(String),
    #[error("{}", tr_with("storage error: {reason}", &[("reason", _0)]))]
    Store(String),
    #[error("{}", tr_with("file error: {reason}", &[("reason", _0)]))]
    File(String),
    #[error("{}", tr_with("network error: {reason}", &[("reason", _0)]))]
    Network(String),
    /// Another computer said something that this SalmOS doesn't know.
    #[error("{}", tr("the other computer has another version of SalmOS. Update both"))]
    OtherVersion,
    /// A package for a later SalmOS, see [`crate::Package::fits`].
    #[error("{}", tr_with("It needs SalmOS {needs} or newer, and this is SalmOS {own}. Update SalmOS first",
        &[("needs", _0), ("own", &Version::own())]))]
    NeedsNewer(Version),
    #[error("{0}")]
    Web(String),
    #[error("{}", tr_with("brain error: {reason}", &[("reason", _0)]))]
    Brain(String),
    #[error("{}", tr_with("screen error: {reason}", &[("reason", _0)]))]
    Screen(String),
}

impl OsError {
    /// Only what is wrong, for a place that already says what it is about.
    pub fn reason(&self) -> String {
        match self {
            OsError::Invalid(reason) => reason.clone(),
            other => other.to_string(),
        }
    }
}

impl From<serde_json::Error> for OsError {
    fn from(error: serde_json::Error) -> Self {
        OsError::Invalid(error.to_string())
    }
}

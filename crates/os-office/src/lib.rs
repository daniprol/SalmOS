//! What Word and Excel files have in common: a zip archive with parts in XML. Whoever changes such a file copies
//! everything that stays, byte by byte.
//!
//! - [`package`]: the parts of the file.
//! - [`relations`]: which part uses which.
//! - [`xml`]: reads a part and changes only some of its elements.

pub mod package;
pub mod relations;
pub mod xml;

use thiserror::Error;

/// Why a file can't be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Unreadable {
    #[error("this is not an Office file, or it is broken: {0}")]
    Broken(String),
    #[error("the archive is damaged: {0}")]
    Damaged(String),
    #[error("the file has a password")]
    Password,
    #[error("the file has the format of an older Office")]
    Old,
    #[error("the file is too large")]
    TooLarge,
}

pub fn broken(reason: impl ToString) -> Unreadable {
    Unreadable::Broken(reason.to_string())
}

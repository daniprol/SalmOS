//! Opens Word files as lines, and changes them in place. A person's file has more in it than anybody here knows:
//! pictures, notes, comments, headers, the settings of printers. So nothing here reads a file into a model and writes
//! that model back. A paragraph that nobody changed is copied byte by byte, and in one that somebody did change, all
//! that doesn't show stays where it was.
//!
//! [`write`] reads its own file again before it gives it away. When a line is not in it as it should be, it refuses.
//!
//! - [`word`]: the parts of the file, and its text as lines.
//! - [`flow`]: which paragraphs and rows of tables there are, and what is between them.
//! - [`paragraph`]: the letters of a paragraph, and what is hidden between them. [`reading`] makes them.
//! - [`props`]: its properties, and those of its letters.
//! - [`styles`] and [`numbering`]: what these say about it.
//! - [`maker`]: one paragraph as its line says.
//! - [`changing`]: other letters and other looks for a paragraph, with [`differing`] and [`tidying`].
//! - [`layout`]: the whole text with other lines, and [`layout::keeping`] what is between them.
//! - [`writing`]: the whole file, and [`comparing`] it with what should be in it.
//! - [`mod@pictures`]: the pictures in the text.
//! - [`adding`]: one more picture.
//! - [`mod@comments`]: what people have written about the text, and [`anchors`], where that is in it.
//! - [`rows`]: the same for the cells of a row.
//! - [`columns`]: columns that come and go in a table.
//! - [`mod@blank`]: a new file.

mod adding;
#[cfg(test)]
mod adding_tests;
mod anchors;
mod blank;
mod changing;
mod columns;
#[cfg(test)]
mod columns_tests;
mod comments;
#[cfg(test)]
mod comments_tests;
mod comparing;
mod differing;
mod flow;
mod layout;
mod maker;
mod numbering;
mod paragraph;
mod pictures;
mod props;
mod reading;
mod rows;
mod styles;
#[cfg(test)]
mod tests;
mod tidying;
mod word;
mod writing;

use os_core::{FileLines, Line, OsError, tr};
use os_office::Unreadable;
use thiserror::Error;

pub use adding::NewPicture;
pub use pictures::Found;

/// The endings of the files that this can open.
pub const ENDINGS: &[&str] = &["docx", "docm"];

/// Why a file is not written.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Refused {
    #[error(transparent)]
    Unreadable(#[from] Unreadable),
    #[error("something in the text is not from this file")]
    Stranger,
    #[error("a row has another number of cells")]
    Cells,
    #[error("a section would lose its page")]
    Section,
    #[error("something would get lost: {0}")]
    Lost(String),
}

/// The lines of a file. One with no bytes is a new one.
pub fn read(bytes: &[u8]) -> Result<FileLines, OsError> {
    let blank = if bytes.is_empty() { blank::blank().map_err(unreadable)? } else { Vec::new() };
    let mut word =
        word::Word::open(if bytes.is_empty() { &blank } else { bytes }).map_err(unreadable)?;
    let read_only = word.read_only.clone();
    Ok(FileLines { lines: word.lines().map_err(unreadable)?, read_only })
}

/// The pictures of a file, for the letters that stand for them in its lines.
pub fn pictures(bytes: &[u8]) -> Result<Vec<Found>, OsError> {
    // A new file has none.
    if bytes.is_empty() { Ok(Vec::new()) } else { pictures::pictures(bytes).map_err(unreadable) }
}

/// The file with these lines instead of its own.
pub fn write(original: &[u8], lines: &[Line]) -> Result<Vec<u8>, OsError> {
    let blank = if original.is_empty() { blank::blank().map_err(unreadable)? } else { Vec::new() };
    writing::write(if original.is_empty() { &blank } else { original }, lines).map_err(in_words)
}

/// The file with one more picture at its end, and the letter that stands for it.
pub fn add_picture(original: &[u8], picture: &NewPicture) -> Result<(Vec<u8>, char), OsError> {
    let blank = if original.is_empty() { blank::blank().map_err(unreadable)? } else { Vec::new() };
    let original = if original.is_empty() { &blank } else { original };
    adding::add_picture(original, picture).map_err(in_words)
}

fn in_words(error: Refused) -> OsError {
    OsError::File(match error {
        Refused::Unreadable(error) => return unreadable(error),
        Refused::Stranger => {
            tr("a picture, note or table from another document can't be put here").into()
        }
        Refused::Cells => tr("a row of this table needs as many cells as it had").into(),
        Refused::Section => tr("a part of the document with its own page would get lost").into(),
        Refused::Lost(_) => {
            tr("something in this Word file would get lost, so it was not saved").into()
        }
    })
}

fn unreadable(error: Unreadable) -> OsError {
    OsError::File(match error {
        Unreadable::TooLarge => tr("this file is too large").into(),
        Unreadable::Password => tr("the file has a password, and can't be opened here").into(),
        Unreadable::Old => {
            tr("the file has the format of an older Office. Save it there in the new one").into()
        }
        Unreadable::Damaged(_) => tr("the file is damaged, or a part of it is missing").into(),
        Unreadable::Broken(_) => tr("this is no Word file, or it is broken").into(),
    })
}

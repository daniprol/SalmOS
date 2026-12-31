//! Files that are open as documents. They can be larger than what an app gets as one text.

use std::fs;

use os_core::{OsError, tr, tr_with};

use super::super::copies::modified;
use super::super::text_file;
use super::{MEGABYTE, Workspace, making, too_large};

/// A key in a document of this size takes a few milliseconds.
const MAX_DOCUMENT_BYTES: u64 = 10 * MEGABYTE;
/// The same for files that are no text, which are much larger than what is in them.
const MAX_FILE_BYTES: u64 = 50 * MEGABYTE;
/// Letters in one line. A longer one is not for people, and nobody could scroll through it.
const MAX_LINE_BYTES: usize = 100_000;

/// Tells whether a file is still the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    modified: u64,
}

impl Workspace {
    /// The text of a file, and its stamp from just before it was read.
    pub(crate) fn read_document(&self, path: &str) -> Result<(String, Option<Stamp>), OsError> {
        let stamp = self.stamp(path);
        let text =
            self.text_within(path, MAX_DOCUMENT_BYTES)?.ok_or_else(|| making::missing(path))?;
        if text.lines().any(|line| line.len() > MAX_LINE_BYTES) {
            return Err(OsError::File(tr_with(
                "`{path}` has a line that is too long to show",
                &[("path", &path)],
            )));
        }
        Ok((text, stamp))
    }

    pub(crate) fn save_document(&self, path: &str, text: &str) -> Result<Option<Stamp>, OsError> {
        if text.len() as u64 > MAX_DOCUMENT_BYTES {
            let problem = tr("`{path}` would be larger than {size} MB");
            return Err(too_large(problem, path, MAX_DOCUMENT_BYTES));
        }
        self.save(path, &text_file::with_plain_ends(text))?;
        Ok(self.stamp(path))
    }

    /// The same for a file that is no text.
    pub(crate) fn read_whole_document(&self, path: &str) -> Result<Vec<u8>, OsError> {
        self.find_file(path)?;
        self.bytes_up_to(path, MAX_FILE_BYTES)?.ok_or_else(|| making::missing(path))
    }

    pub(crate) fn save_whole_document(
        &self,
        path: &str,
        bytes: &[u8],
    ) -> Result<Option<Stamp>, OsError> {
        self.find_file(path)?;
        self.write_bytes(path, bytes)?;
        Ok(self.stamp(path))
    }

    /// `None` when there is no such file.
    pub(crate) fn stamp(&self, path: &str) -> Option<Stamp> {
        let details =
            fs::metadata(self.find_file(path).ok()?).ok().filter(fs::Metadata::is_file)?;
        Some(Stamp { size: details.len(), modified: modified(&details) })
    }
}

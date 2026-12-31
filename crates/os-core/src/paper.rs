//! Files made for the eyes of people: PDFs, scans and photos. This is how everybody else gets to what is in them: an app
//! or an agent reads the words, and a model that can see looks at a page.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::OsError;

/// Reads a PDF or a picture. It takes a while and the file can be broken, so it is called on a background thread.
pub type PaperReader = Arc<dyn Fn(&Path, Want) -> Result<Paper, OsError> + Send + Sync>;

/// What somebody wants of such a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// Only words. A photo has none.
    Words,
    /// The words, and a picture of the first pages that have none, such as those of a scan.
    WordsOrPictures,
    /// How this page looks, from 0. A photo has only one.
    Page(usize),
}

/// What is in such a file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Paper {
    /// How many pages the file has.
    pub pages: usize,
    /// The words of each page, with spaces between the columns of a table. An empty text for a page that has no words.
    /// Fewer than `pages` when the file is so long that it would take too much time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// Which page, from 0, and how it looks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<(usize, PictureForModel)>,
}

/// A picture for a language model, small enough to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureForModel {
    /// What it shows, such as `scan.pdf, page 2`.
    #[serde(default)]
    pub name: String,
    pub w: u32,
    pub h: u32,
    /// Such as `image/jpeg`.
    pub kind: String,
    /// The file in Base64, as all providers want it.
    pub data: String,
}

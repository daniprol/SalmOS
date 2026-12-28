//! What a widget shows of a document. The app says which document and how, and the OS fills in the rest.

use serde::{Deserialize, Serialize};

use super::cells::CELL;
use super::looks::CellMark;
use super::results::Results;
use super::{Line, LineKind, Mark};
use crate::picture::PictureInText;
use crate::spelling::WordHere;

/// How a document looks in its widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentLook {
    /// Numbered lines with letters of equal width. Long lines go on beyond the edge.
    #[default]
    Code,
    /// A page to read and write on.
    Page,
    /// The lines of a CSV file, or of a sheet in a book, as rows of cells. The `letter` of a [`Spot`] is the column then.
    Table,
}

/// What a widget has to know about the whole file to show a part of it as a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableShape {
    /// The sign between two cells.
    pub separator: char,
    /// The number of the first row in [`Seen::lines`], from 0. A row of a file can have several lines, and the
    /// formulas count rows.
    #[serde(default)]
    pub first_row: usize,
    /// How wide each column is, in letters.
    pub widths: Vec<usize>,
    /// What is special about the columns of a sheet in a book: how wide somebody made them, and which ones are hidden.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<CellMark>,
}

/// Where something is in a document. Both count from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Spot {
    pub line: usize,
    /// It can be larger than the line is long, and then it is the end of it.
    #[serde(default)]
    pub letter: usize,
}

/// What somebody has selected. The caret is at `to`, which can be before `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Selection {
    pub from: Spot,
    pub to: Spot,
}

/// Some lines that another version of a document doesn't have, or had and lost.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Changed {
    /// The first of the new lines.
    pub at: usize,
    /// How many are new. None when lines are only gone.
    pub count: usize,
    /// The lines that were there before.
    pub old: Vec<String>,
}

/// The changes that give back what another version of a document has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakeBack {
    /// The path of the other version, which is open too.
    pub against: String,
    /// Only what is different in these lines. Without it, everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Selection>,
}

/// The part of a document around what is on the screen. The widget asks for others as it scrolls. When it shows one sheet
/// of a book, all lines are counted from the first row of this sheet, and the rest of the document is not there.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Seen {
    /// The index of the first of `lines`.
    pub first: usize,
    pub lines: Vec<Line>,
    /// The colors of code, which are no part of the document: one list for each of `lines`, or none at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<Vec<Mark>>,
    /// What each of `lines` is on a page, when the file says it with signs, like Markdown. Otherwise empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<LineKind>,
    /// Whether the lines say themselves what they look like, as in a Word file. Then somebody can change that too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_rich: bool,
    /// The number of each of `lines` in its list, such as `3.`, or none at all when nothing here has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<String>,
    /// The pictures of the letters in `lines` that stand for one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<PictureInText>,
    /// What cells show instead of their words: one list for each of `lines`, or none at all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Results,
    /// What is different from the document that it is compared with, for the lines that are here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Changed>,
    /// Only for [`DocumentLook::Table`]. Then `lines` begin with a whole row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<TableShape>,
    /// The word where the person is, when it is spelled wrong or one of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<WordHere>,
    /// How many lines the whole document has.
    pub total: usize,
    /// Grows with every change.
    pub version: u64,
    /// Why there is nothing to see, such as `notes.txt does not exist`. Usually empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub problem: String,
}

impl Selection {
    /// A caret with nothing selected.
    pub fn caret(spot: Spot) -> Self {
        Selection { from: spot, to: spot }
    }

    pub fn is_empty(&self) -> bool {
        self.from == self.to
    }

    /// The first and the last end of it.
    pub fn ends(&self) -> (Spot, Spot) {
        (self.from.min(self.to), self.from.max(self.to))
    }
}

impl Seen {
    /// Whether it is a sheet of a book, which has a place for looks and widths.
    pub fn is_book(&self) -> bool {
        self.table.as_ref().is_some_and(|table| table.separator == CELL)
    }
}

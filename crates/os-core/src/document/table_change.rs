//! What somebody wants from a table, in the words that people use for it. The OS makes the steps from it: also those
//! for the formulas that are about cells that move.

use serde::{Deserialize, Serialize};

use super::looks::CellLook;

/// `at` and `from` name cells as in every spreadsheet: `B2`, `B2:C5`, the rows `3:4` or the columns `B:C`. In a book they
/// can have a sheet before them, as in `Prices!B2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
pub enum TableChange {
    /// Writes a text or a formula into cells. One text goes into all of them. Several have a tab between cells and
    /// a line for each row, and begin in the first cell.
    Put { at: String, text: String },
    /// Makes empty rows or columns, as many as `at` names, and before them.
    Insert { at: String },
    /// Takes rows or columns out.
    Remove { at: String },
    /// Goes on with the cells of `from` in those of `at`: numbers count on, and formulas move along.
    Fill { at: String, from: String },
    /// Puts the rows in the order of what they have in the column of `by`. Without `at` these are the rows around the
    /// cell `by` up to the next empty ones, but not the names at the top.
    Sort {
        by: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<String>,
        /// The largest first.
        #[serde(default)]
        down: bool,
    },
    /// Gives cells a look such as bold or a color, or takes it away. This and all below only work in a book, because a
    /// CSV file has no place for it.
    Look {
        at: String,
        look: CellLook,
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        on: bool,
    },
    /// Makes columns so many letters wide.
    Width { at: String, letters: u32 },
    /// Makes one large cell of several. It keeps the words of the first one.
    Merge { at: String },
    /// Makes single cells again of all large ones in `at`.
    Unmerge { at: String },
    /// Makes an empty sheet after the last one.
    AddSheet { name: String },
    /// Gives a sheet another name, also in the formulas about it.
    RenameSheet { sheet: String, name: String },
    /// Takes a sheet out with all that is on it. Formulas about it say `#REF!` then.
    RemoveSheet { sheet: String },
}

fn yes() -> bool {
    true
}

fn is_yes(on: &bool) -> bool {
    *on
}

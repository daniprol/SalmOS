//! Changes an Excel file in place. A person's file has more in it than any library understands:
//! charts, pictures, comments, macros, settings of printers. So nothing here reads a file into a model
//! and writes that model back. [`save`] takes the original bytes and the steps of the person, changes
//! the few places that the steps are about, and copies everything else byte by byte.
//!
//! It does a step completely or refuses all of them with the reason. It never loses something silently.
//!
//! - [`place`]: cells, areas, and where they go when rows or columns come and go.
//! - [`os_office`]: the parts of the file, which is a zip archive, and [`xml`] for what is in them.
//! - [`mod@blank`]: a new file.
//! - [`book`]: the sheets, and which part belongs to which.
//! - [`open`]: reads a file for a screen.
//! - [`cells`]: puts values, formulas and formats into cells, and [`cell`] is one of them.
//! - [`columns`]: how wide the columns are.
//! - [`shared`]: formulas that many cells share.
//! - [`formula`]: finds and changes the references in a formula, and [`reference`] is one of them.
//! - [`typed`]: makes a formula that a person typed ready for a file.
//! - [`sheets`]: adds and renames sheets, merges cells, and [`removing`] takes a sheet out.
//! - [`tables`]: areas with a name and columns, which have to fit their cells.
//! - [`styles`]: gives cells another look, and [`looks`] says what they look like.
//! - [`moving`]: takes everything along when rows or columns come and go, or a sheet has a new name.
//! - [`results`]: the saved results of the formulas, so that none is out of date.
//! - [`calc`]: asks IronCalc for them.
//! - [`live`]: asks it for the results of cells that are on a screen and in no file yet.
//! - [`parts`]: gives it cells for parts of tables, such as `Prices[Amount]`.

mod blank;
mod book;
mod calc;
mod cell;
mod cells;
mod charts;
mod columns;
mod comments;
mod formula;
#[cfg(feature = "calculator")]
pub mod live;
mod looks;
mod moving;
mod open;
#[cfg(feature = "calculator")]
mod parts;
mod place;
mod reference;
mod removing;
mod results;
mod shared;
mod sheets;
mod styles;
mod tables;
#[cfg(all(test, feature = "calculator"))]
mod tests;
mod typed;
mod xml;

use std::collections::BTreeMap;

use os_office::{Unreadable, package};
use thiserror::Error;

pub use blank::blank;
use book::Book;
use cells::{CellEdit, New};
pub use charts::{Chart, Series};
pub use columns::Columns;
pub use formula::translate;
pub use looks::{Look, Side};
pub use moving::{Change, formula_after};
pub use open::{Name, OpenCell, OpenSheet, Opened, open};
pub use place::{Area, Axis, Place, Shift, column_name, parse_column, parse_row};
pub use reference::{quoted, same_sheet};
pub use sheets::is_good_name;

/// What a cell has.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    /// Such as `#N/A`.
    Error(String),
    /// Without `=`, in English and with commas, such as `SUM(A1:A3)`.
    Formula(String),
}

/// Something that the person did. Rows and columns count from 0.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Set {
        sheet: String,
        at: Place,
        content: Content,
    },
    /// Shows the numbers of an area in another way, such as `0.00%`.
    Format {
        sheet: String,
        area: Area,
        code: String,
    },
    /// Gives a cell exactly this look. What a [`Look`] doesn't know, such as borders, stays.
    Look {
        sheet: String,
        at: Place,
        look: Look,
    },
    /// Makes columns wider or narrower, in letters of the usual size.
    Width {
        sheet: String,
        first: u32,
        last: u32,
        width: f64,
    },
    /// Rows or columns come or go.
    Shift {
        sheet: String,
        shift: Shift,
    },
    /// The new sheet is the last one.
    AddSheet {
        name: String,
    },
    RenameSheet {
        from: String,
        to: String,
    },
    /// Formulas about it say `#REF!` then.
    RemoveSheet {
        name: String,
    },
    /// The first cell keeps its content, the others lose theirs.
    Merge {
        sheet: String,
        area: Area,
    },
    Unmerge {
        sheet: String,
        area: Area,
    },
}

/// Why the steps can't be done without losing something. The file is as it was.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum Refused {
    #[error("this is not an Excel file, or it is broken: {0}")]
    Broken(String),
    #[error("the file has a password")]
    Password,
    #[error("the file has the format of an older Office")]
    Old,
    #[error("the file is too large")]
    TooLarge,
    #[error("the file has a signature, which every change would break")]
    Signed,
    #[error("there is no sheet called `{0}`")]
    NoSheet(String),
    #[error("a sheet can't be called `{0}`")]
    SheetName(String),
    #[error("a file needs a sheet that isn't hidden")]
    LastSheet,
    #[error("the change goes through {0}")]
    Cuts(Whole),
    #[error("something would be pushed off the end of the sheet")]
    NoRoom,
    #[error("this can't be in a cell: {0}")]
    Content(String),
    #[error("SalmOS doesn't know how to move this: {0}")]
    Unknown(String),
}

impl From<Unreadable> for Refused {
    fn from(error: Unreadable) -> Self {
        match error {
            Unreadable::Broken(reason) | Unreadable::Damaged(reason) => Refused::Broken(reason),
            Unreadable::Password => Refused::Password,
            Unreadable::Old => Refused::Old,
            Unreadable::TooLarge => Refused::TooLarge,
        }
    }
}

fn broken(reason: impl ToString) -> Refused {
    Refused::Broken(reason.to_string())
}

/// Things that only stay whole, or have to change in a way that isn't built yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Whole {
    #[error("a table")]
    Table,
    #[error("a filter")]
    Filter,
    #[error("a pivot table")]
    Pivot,
    #[error("a formula that fills several cells")]
    Array,
    #[error("merged cells")]
    Merged,
    #[error("a picture or chart")]
    Drawing,
    #[error("a formula about several sheets at once")]
    ManySheets,
}

/// The new file.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub bytes: Vec<u8>,
    /// How many saved results of formulas are new.
    pub results: usize,
    /// How many formulas have no saved result now, because IronCalc can't calculate them. Excel does it when
    /// it opens the file.
    pub left_to_excel: usize,
}

/// Who finds the new results of the formulas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calculator {
    IronCalc,
    /// Only Excel, when it opens the file. For files that take IronCalc too long.
    Excel,
}

/// The original file with `steps`, in their order. It takes a while and the file may be hostile, so call it
/// where a crash or a long wait does no harm.
pub fn save(original: &[u8], steps: &[Step], calculator: Calculator) -> Result<Saved, Refused> {
    let mut book = Book::open(original)?;
    if steps.is_empty() {
        return Ok(Saved { bytes: original.to_vec(), results: 0, left_to_excel: 0 });
    }
    let mut rest = steps;
    while let Some(step) = rest.first() {
        let edits = edits_at_the_start(rest);
        if edits > 0 {
            edit(&mut book, &rest[..edits])?;
            rest = &rest[edits..];
            continue;
        }
        match step {
            Step::Set { .. } | Step::Format { .. } | Step::Look { .. } => {}
            Step::Width { sheet, first, last, width } => {
                columns::set_width(&mut book, sheet, *first..=*last, *width)?
            }
            Step::Shift { sheet, shift } => {
                moving::apply(&mut book, &Change::Shift { sheet: sheet.clone(), shift: *shift })?
            }
            Step::AddSheet { name } => sheets::add(&mut book, name)?,
            Step::RenameSheet { from, to } => sheets::rename(&mut book, from, to)?,
            Step::RemoveSheet { name } => removing::remove(&mut book, name)?,
            Step::Merge { sheet, area } => sheets::merge(&mut book, sheet, *area)?,
            Step::Unmerge { sheet, area } => sheets::unmerge(&mut book, sheet, *area)?,
        }
        rest = &rest[1..];
    }
    results::refresh(original, book, steps, calculator)
}

/// How many steps at the start only change cells of one sheet. They are done together, because a sheet can be large.
fn edits_at_the_start(steps: &[Step]) -> usize {
    let sheet_of = |step: &Step| match step {
        Step::Set { sheet, .. } | Step::Format { sheet, .. } | Step::Look { sheet, .. } => {
            Some(sheet.clone())
        }
        _ => None,
    };
    let first = steps.first().and_then(sheet_of);
    steps.iter().take_while(|step| first.is_some() && sheet_of(step) == first).count()
}

fn edit(book: &mut Book, steps: &[Step]) -> Result<(), Refused> {
    let mut edits: BTreeMap<Place, CellEdit> = BTreeMap::new();
    let mut name = "";
    for step in steps {
        match step {
            Step::Set { sheet, at, content } => {
                name = sheet;
                edits.entry(*at).or_default().new = Some(New::Content(content.clone()));
            }
            Step::Look { sheet, at, look } => {
                name = sheet;
                let edit = edits.entry(*at).or_default();
                (edit.look, edit.format) = (Some(look.clone()), None);
            }
            Step::Format { sheet, area, code } => {
                name = sheet;
                if area.count() > MAX_FORMATTED {
                    return Err(Refused::TooLarge);
                }
                for at in area.places() {
                    edits.entry(at).or_default().format = Some(code.clone());
                }
            }
            _ => {}
        }
    }
    cells::edit(book, name, &edits)
}

/// The cells that one step can give a format.
const MAX_FORMATTED: u64 = 1_000_000;

//! An open document: plain data that the OS holds for the apps, and the steps that change it.
//!
//! A document is a list of [`Line`]s. A line is a line of code, and also a paragraph of a letter. Everything
//! else, such as colors, comes from the lines and is never stored.
//!
//! A [`Step`] takes some lines out and puts others in their place. It holds both, so it works in both
//! directions, and it only works while the old lines are still there. That is all there is to undo, to two
//! people in the same text, and to an agent that works in a file while the person does.
//!
//! - [`cells`]: the lines of a CSV file as the cells of a table.
//! - [`block`]: how a block of cells is copied, and how others take its place.
//! - [`files`]: files that are no text and still open as documents.
//! - [`mod@line`]: a line, its kind and its marks.
//! - [`step`]: how steps are applied, turned around, joined, and moved out of each other's way.
//! - [`typing`]: what a key does to the lines.
//! - [`view`]: the part of a document that a widget shows.
//! - [`words`]: finding words, and putting others in their place.

mod block;
pub mod cells;
mod files;
mod line;
mod step;
mod typing;
mod view;
mod words;

pub use block::{Block, Rows, as_copied, column_name};
pub use files::{FileFormat, FileLines, FileReader, FileWriter};
pub use line::{Line, LineKind, Mark, MarkLook, lines_of, text_of};
pub use step::Step;
pub use typing::{put, selected_text};
pub use view::{Changed, DocumentLook, Seen, Selection, Spot, TableShape, TakeBack};
pub use words::{Places, Replace, Words};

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
//! - [`charts`]: the charts that an Excel file has.
//! - [`mod@columns`]: columns that come and go in the tables of a page.
//! - [`mod@comments`]: what people have written beside the words of a page.
//! - [`content`]: what the words in a cell mean, and [`mod@dates`] for days and times.
//! - [`large`]: cells that are several in one.
//! - [`lists`]: the numbers of the lines in lists.
//! - [`looks`]: what cells look like.
//! - [`files`]: files that are no text and still open as documents.
//! - [`mod@line`]: a line, its kind and its marks.
//! - [`objects`]: pictures and other things in a line that are no text.
//! - [`plain`]: lines for whoever reads and writes only texts.
//! - [`results`]: what formulas show.
//! - [`markdown`]: what the signs of Markdown mean on a page.
//! - [`rich`]: styles in a file without signs, such as a Word file.
//! - [`rows`]: typing in the tables of a page.
//! - [`signs`]: writing those signs around words.
//! - [`mod@sheets`]: where each sheet of a book is.
//! - [`step`]: how steps are applied, turned around, joined, and moved out of each other's way.
//! - [`mod@table_change`]: what somebody wants from a table.
//! - [`style`]: giving a style to words and lines.
//! - [`typing`]: what a key does to the lines.
//! - [`view`]: the part of a document that a widget shows.
//! - [`words`]: finding words, and putting others in their place.

mod block;
pub mod cells;
pub mod charts;
pub mod columns;
mod comments;
pub mod content;
mod dates;
mod files;
mod kept_looks;
pub mod large;
mod line;
pub mod lists;
pub mod looks;
pub mod markdown;
pub mod objects;
mod pasting;
mod plain;
mod put_cells;
pub mod results;
mod rich;
mod rows;
pub mod sheets;
mod signs;
mod step;
mod style;
#[cfg(test)]
mod style_tests;
mod table_change;
mod typing;
mod view;
mod words;

pub use block::{Block, Named, Rows, as_copied, column_name};
pub use comments::{Comment, CommentChange, Note};
pub use files::{
    FileFormat, FileLines, FileReader, FileWriter, PictureAdder, PictureFinder, Printer,
};
pub use line::{Align, Line, LineKind, Mark, MarkLook, lines_of, rewritten, text_of};
pub use pasting::{insert, selected_lines};
pub use results::Calculator;
pub use rows::table_in;
pub use step::Step;
pub use style::{Page, Style, StyleHere};
pub use table_change::TableChange;
pub use typing::{put, selected_text};
pub use view::{Changed, DocumentLook, Seen, Selection, Spot, TableShape, TakeBack};
pub use words::{Places, Replace, Words, word_at};

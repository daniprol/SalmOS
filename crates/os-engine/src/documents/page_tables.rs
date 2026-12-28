//! Rows and columns that come and go in the tables of a page, such as those of a Word file. They have the names that
//! cells have in a spreadsheet, and `A1` is the first one of the table where the person is.

use os_core::document::Named;
use os_core::document::columns::{Stuck, cells_selected, insert_columns, remove_columns};
use os_core::{Line, OsError, Selection, Spot, Step, TableChange, tr, tr_with};

use super::Document;

impl Document {
    /// The name of the selected cells, such as `B2`, when the caret is in a table of a page.
    pub(super) fn cells_on_page(&self, selection: Selection) -> Option<String> {
        let (_, block) = cells_selected(self.lines(), selection).filter(|_| self.is_rich())?;
        Some(block.name())
    }

    /// The step that does these changes, and where the caret is then.
    pub(super) fn change_on_page(
        &self,
        selection: Selection,
        changes: &[TableChange],
    ) -> Result<(Option<Step>, Selection), OsError> {
        let nowhere = || OsError::Invalid(tr("the caret is in no table").into());
        let (place, block) = cells_selected(self.lines(), selection).ok_or_else(nowhere)?;
        let old = &self.lines()[place.clone()];
        let mut rows = old.to_vec();
        // The caret goes to the first new cell, or to the one that takes the place of the last one that is gone.
        let mut caret = Spot { line: block.top, letter: block.left };
        for change in changes {
            let (at, inserts) = match change {
                TableChange::Insert { at } => (at, true),
                TableChange::Remove { at } => (at, false),
                _ => {
                    let text = tr("in a table of a page, only rows and columns can come and go");
                    return Err(OsError::Invalid(text.into()));
                }
            };
            match Named::parse(at) {
                Some(Named { rows: Some((first, last)), columns: None }) => {
                    change_rows(&mut rows, first, last, inserts)?;
                    caret.line = first;
                }
                Some(Named { rows: None, columns: Some((first, last)) }) => {
                    let changed = if inserts {
                        insert_columns(&rows, first, last - first + 1)
                    } else {
                        remove_columns(&rows, first..last + 1)
                    };
                    rows = changed.map_err(in_words)?;
                    caret.letter = first;
                }
                _ => {
                    let text = tr_with(
                        "“{name}” names no rows such as 2:3, and no columns such as B:C",
                        &[("name", at)],
                    );
                    return Err(OsError::Invalid(text));
                }
            }
        }
        // A document has at least one line, also when it was only this table.
        if rows.is_empty() && old.len() == self.lines().len() {
            rows.push(Line::default());
        }
        let row = caret.line.min(rows.len().saturating_sub(1));
        let line = (place.start + row).min(self.lines().len() - old.len() + rows.len() - 1);
        let letter = rows
            .get(row)
            .map_or(0, |row| row.start_of_cell(caret.letter.min(row.cell_count() - 1)));
        let step = Step::Lines { at: place.start, old: old.to_vec(), new: rows };
        let is_new = matches!(&step, Step::Lines { old, new, .. } if old != new);
        Ok((is_new.then_some(step), Selection::caret(Spot { line, letter })))
    }
}

fn change_rows(
    rows: &mut Vec<Line>,
    first: usize,
    last: usize,
    inserts: bool,
) -> Result<(), OsError> {
    if !inserts {
        let count = rows.len();
        rows.drain(first.min(count)..(last + 1).min(count));
        return Ok(());
    }
    let above = first.checked_sub(1).and_then(|above| rows.get(above));
    let like = above.or(rows.first()).filter(|_| first <= rows.len());
    let far = || OsError::Invalid(tr("this is too far away from the other cells").into());
    let like = like.filter(|_| last - first < MOST_ROWS).ok_or_else(far)?;
    let new = vec![like.empty_row(); last - first + 1];
    rows.splice(first..first, new);
    Ok(())
}

/// Nobody needs more new rows at once.
const MOST_ROWS: usize = 1000;

fn in_words(stuck: Stuck) -> OsError {
    OsError::Invalid(match stuck {
        Stuck::Merged => {
            tr("this table has merged cells, so its columns can't come or go here").into()
        }
        Stuck::TooMany => tr("a table on a page can't have so many columns").into(),
    })
}

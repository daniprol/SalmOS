//! Cells that are copied and pasted in a table. A formula that was copied here is about the cells beside its new
//! place then, as in every spreadsheet. One that was cut, or comes from elsewhere, stays as it is.

use os_core::Spot;
use os_core::document::cells::{cells_of, rows_of};
use os_core::document::{as_copied, lines_of, text_of};
use os_xlsx::{Place, translate};

use super::sheet::Cells;
use super::typeable;
use crate::ui::events::Controller;

/// More cells than this get one formula as it is.
const MOST_CELLS: usize = 20_000;

/// The cells that were copied last.
pub struct CopiedCells {
    /// What they showed. That is on the clipboard too, because other programs want results and no formulas.
    shown: String,
    /// What they say.
    text: String,
    /// Formulas that are cut stay about the same cells.
    is_cut: bool,
    /// The first one, with the number of its row.
    from: Spot,
}

impl Controller {
    /// `copied` is what the selected cells show and what they say.
    pub(super) fn remember_copied(
        &mut self,
        copied: Option<&(String, String)>,
        is_cut: bool,
        cells: &Cells,
    ) {
        let first = cells.selection.block().start();
        let line = cells.row_number(first.line);
        self.copied_cells = copied.zip(line).map(|((shown, text), line)| CopiedCells {
            shown: shown.clone(),
            text: text.clone(),
            is_cut,
            from: Spot { line, ..first },
        });
    }

    /// What Ctrl+V writes into the selected cells.
    pub(super) fn cells_to_paste(&self, cells: &Cells) -> String {
        let text = typeable(&self.clipboard);
        let block = cells.selection.block();
        let copied = self.copied_cells.as_ref().filter(|it| typeable(&it.shown) == text);
        let Some((copied, top)) = copied.zip(cells.row_number(block.top)) else { return text };
        let text = copied.text.clone();
        if copied.is_cut || !text.contains('=') {
            return text;
        }
        let lines = lines_of(&text);
        let rows = rows_of(&lines, '\t').into_iter();
        let mut rows: Vec<Vec<String>> =
            rows.map(|row| cells_of(&text_of(&lines[row]), '\t')).collect();
        // One formula goes into all of the selected cells, and is another one in each.
        let one = match &mut rows[..] {
            [row] if row.len() == 1 => row.pop(),
            _ => None,
        };
        let (height, width) = (block.bottom - block.top + 1, block.right - block.left + 1);
        let is_one = one.is_some();
        if let Some(one) = one {
            if height.saturating_mul(width) > MOST_CELLS {
                return text;
            }
            rows = vec![vec![one; width]; height];
        }
        let place = |row: usize, column: usize| Place::new(row as u32, column as u32);
        for (row, cells) in rows.iter_mut().enumerate() {
            for (column, cell) in cells.iter_mut().enumerate() {
                let (r, c) = if is_one { (0, 0) } else { (row, column) };
                let from = place(copied.from.line + r, copied.from.letter + c);
                if let Some(formula) = cell.strip_prefix('=') {
                    let to = place(top + row, block.left + column);
                    *cell = format!("={}", translate(formula, from, to));
                }
            }
        }
        let row = |row: &Vec<String>| row.iter().map(|it| as_copied(it)).collect::<Vec<_>>();
        rows.iter().map(|it| row(it).join("\t")).collect::<Vec<_>>().join("\n")
    }
}

//! Where an agent takes rows from, see `handing.rs`: a list or a table in a window, a sheet, or a CSV file.

use os_core::document::lines_of;
use os_core::{Command, DocumentLook, GivenRow, UiNode, rows_given};

use super::handing::HandedOver;
use crate::desktop::Window;
use crate::documents::table::{Table, sheet_in};
use crate::runtime::Runtime;

/// A table document in a window.
pub(super) struct Sheet {
    pub path: String,
    pub sheet: String,
}

impl Runtime {
    pub(super) fn view_of(&self, window_id: &str) -> Option<UiNode> {
        let window: &Window = self.windows.get(window_id)?;
        Some(self.window_view(window, false, false))
    }

    /// The rows that the agent wants from a window or a file.
    pub(super) fn rows_of(&self, what: &HandedOver) -> Result<Vec<GivenRow>, String> {
        if self.windows.get(&what.from).is_none() {
            return self.rows_of_file(&what.from, &what.rows);
        }
        let view = self.view_of(&what.from).ok_or("the window is gone")?;
        let node = view.find(&what.widget);
        if let Some(sheet) = node.and_then(sheet_of) {
            return self.rows_of_sheet(&what.from, &sheet, &what.rows);
        }
        // Rows with buttons are widgets of their own, so the window is their list.
        if node.is_none()
            && !view.giving_rows().is_empty()
            && !all_in(&view).into_iter().any(is_source)
        {
            return given_by(&view, &what.rows);
        }
        let count = match node {
            Some(UiNode::List { items, .. }) => items.len(),
            Some(UiNode::Table { rows, .. }) => rows.len(),
            Some(UiNode::Checkbox { .. }) => 1,
            _ => 0,
        };
        let all = (0..count).collect();
        let wanted = if what.rows.is_empty() { all } else { what.rows.clone() };
        if let Some(missing) = wanted.iter().find(|row| **row >= count && count > 0) {
            return Err(format!(
                "`{}` has {count} rows, from 0, and no row {missing}",
                what.widget
            ));
        }
        node.and_then(|node| rows_given(node, &wanted)).ok_or_else(|| {
            let known: Vec<&str> = all_in(&view)
                .into_iter()
                .filter(|it| is_source(it))
                .filter_map(UiNode::id)
                .collect();
            let (widget, window) = (&what.widget, &what.from);
            format!(
                "`{widget}` in `{window}` has no rows. These widgets have some: {}",
                known.join(", ")
            )
        })
    }

    /// Rows of a CSV or Excel file that a window shows.
    fn rows_of_sheet(
        &self,
        window: &str,
        sheet: &Sheet,
        wanted: &[usize],
    ) -> Result<Vec<GivenRow>, String> {
        rows_below_names(&self.cells_in(window, sheet)?, wanted)
    }

    /// The same for a CSV file that no window has to show.
    fn rows_of_file(&self, path: &str, wanted: &[usize]) -> Result<Vec<GivenRow>, String> {
        let reach = self.workspace.reach(&Command::ReadFile { path: path.into(), lines: None });
        if reach.is_private || reach.is_hidden {
            return Err(format!("`{path}` is private"));
        }
        let text = self.workspace.read(path).map_err(|error| error.to_string())?;
        let lines = lines_of(&text);
        let place = sheet_in(&lines, "").map_err(|error| error.to_string())?;
        let table = Table::of(&lines, &place);
        let cells: Vec<_> = table.rows().iter().map(|row| table.cells(row)).collect();
        rows_below_names(&cells, wanted)
    }

    pub(super) fn cells_in(&self, window: &str, sheet: &Sheet) -> Result<Vec<Vec<String>>, String> {
        let lines =
            self.document_of(window, &sheet.path).map_err(|error| error.to_string())?.lines();
        let place = sheet_in(lines, &sheet.sheet).map_err(|error| error.to_string())?;
        let table = Table::of(lines, &place);
        Ok(table.rows().iter().map(|row| table.cells(row)).collect())
    }
}

/// The first row has the names. The numbers are those that people see, so the first one below is 2.
fn rows_below_names(cells: &[Vec<String>], wanted: &[usize]) -> Result<Vec<GivenRow>, String> {
    let (names, rows) = cells.split_first().ok_or("this table is empty")?;
    let is_full = |row: &&Vec<String>| row.iter().any(|cell| !cell.trim().is_empty());
    if wanted.is_empty() {
        return Ok(rows.iter().filter(is_full).map(|row| GivenRow::of_cells(names, row)).collect());
    }
    let row = |number: &usize| {
        let row = number.checked_sub(2).and_then(|at| rows.get(at));
        let row = row.map(|row| GivenRow::of_cells(names, row));
        row.ok_or_else(|| {
            format!("this table has the rows 2 to {}, after the row with the names", cells.len())
        })
    };
    wanted.iter().map(row).collect()
}

/// What the `Row`s of a window have for others.
fn given_by(view: &UiNode, wanted: &[usize]) -> Result<Vec<GivenRow>, String> {
    let all = view.giving_rows();
    let row = |at: usize| {
        let row = all.get(at).and_then(|row| rows_given(row, &[0])?.into_iter().next());
        row.ok_or_else(|| format!("this window has {} rows, from 0, and no row {at}", all.len()))
    };
    if wanted.is_empty() {
        return (0..all.len()).map(row).collect();
    }
    wanted.iter().map(|at| row(*at)).collect()
}

fn is_source(node: &UiNode) -> bool {
    sheet_of(node).is_some()
        || matches!(
            node,
            UiNode::List { .. } | UiNode::Table { .. } | UiNode::Checkbox { done_style: true, .. }
        )
}

/// The first table document in a view, or in this widget.
pub(super) fn sheet_of(view: &UiNode) -> Option<Sheet> {
    all_in(view).into_iter().find_map(|node| match node {
        UiNode::Document { path, sheet, look: DocumentLook::Table, .. } if !path.is_empty() => {
            Some(Sheet { path: path.clone(), sheet: sheet.clone() })
        }
        _ => None,
    })
}

fn all_in(node: &UiNode) -> Vec<&UiNode> {
    let mut all = vec![node];
    node.children().into_iter().for_each(|child| all.extend(all_in(child)));
    all
}

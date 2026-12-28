//! Columns that come and go in a table. A new one is as its neighbor is, and the table stays as wide as it was. Cells
//! know which column of the file they are, see [`CellLook::Origin`]. Where some cells are one, nobody can say what a
//! column is, so the rows of such a table don't know theirs, and it stays as it is.

use os_core::Line;
use os_core::document::looks::{CellLook, CellMark, origin_of};
use os_office::Unreadable;
use os_office::xml::{Tag, find_all, replace};

use crate::Refused;
use crate::flow::{BlockKind, Container, Flow, path};
use crate::props::{attribute_of, child};
use crate::rows::cells_in;
use crate::word::inner_of;

/// What a table with other columns than before is like.
#[derive(Debug, Clone, PartialEq)]
pub struct Changed {
    /// For each column the one of the file that it is or looks like.
    pub like: Vec<usize>,
    /// How much wider or narrower each column gets.
    pub scale: f64,
}

/// The table that a block is in.
pub fn table_of(containers: &[Container], inside: Option<usize>) -> Option<usize> {
    path(containers, inside).into_iter().rfind(|it| containers[*it].is_table)
}

/// Whether every cell of a row is one column. `flow` has its cells.
pub fn is_plain(row: &str, flow: &Flow) -> Result<bool, Unreadable> {
    if !flow.containers.is_empty() {
        return Ok(false);
    }
    let inner = inner_of(row)?;
    if let Some(props) = child(inner, "trPr")?
        && (child(props.inner, "gridBefore")?.is_some()
            || child(props.inner, "gridAfter")?.is_some())
    {
        return Ok(false);
    }
    for cell in flow.blocks.iter().filter(|block| block.kind == BlockKind::Cell) {
        let Some(props) = child(inner_of(cell.raw)?, "tcPr")? else { continue };
        if child(props.inner, "gridSpan")?.is_some() || child(props.inner, "hMerge")?.is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Tells the rows of a table their columns, if they have any. `rows` are their lines, and whether each cell is one
/// column.
pub fn name_columns(lines: &mut [Line], rows: &[(usize, bool)]) {
    let count = rows.first().map_or(0, |(at, _)| cells_in(&lines[*at]));
    if rows.iter().all(|(at, is_plain)| *is_plain && cells_in(&lines[*at]) == count) {
        let mark = CellMark { from: 0, to: count, look: CellLook::Origin(0) };
        rows.iter().for_each(|(at, _)| lines[*at].cells.push(mark.clone()));
    }
}

/// For each cell of a row the one of the file that it was. `None` for all when they are the same as in the file.
pub fn origins(old: &Line, new: &Line) -> Result<Option<Vec<Option<usize>>>, Refused> {
    let (before, now) = (cells_in(old), cells_in(new));
    let origins: Vec<_> = (0..now).map(|cell| origin_of(&new.cells, cell)).collect();
    let is_same = origins.iter().copied().eq((0..now).map(Some));
    let known: Vec<usize> = origins.iter().flatten().copied().collect();
    match known.last() {
        None if before == now => Ok(None),
        Some(_) if is_same && before == now => Ok(None),
        Some(last) if known.is_sorted_by(|a, b| a < b) && *last < before => Ok(Some(origins)),
        _ => Err(Refused::Cells),
    }
}

/// What is different about the columns of a table, and the start of its XML for the new ones. `rows` are those that
/// it still has, each as it was and as it is. `None` when all columns are still there and no others.
pub fn change_table(
    open: &str,
    rows: &[(&Line, &Line)],
) -> Result<Option<(Changed, String)>, Refused> {
    let mut found = None;
    for (old, new) in rows {
        found = found.or(origins(old, new)?);
    }
    let Some(origins) = found else { return Ok(None) };
    if rows.iter().any(|(_, new)| cells_in(new) != origins.len()) {
        return Err(Refused::Cells);
    }
    let first = origins.iter().flatten().next().copied().unwrap_or(0);
    let mut last = first;
    let like: Vec<usize> = origins
        .iter()
        .map(|origin| {
            last = origin.unwrap_or(last);
            last
        })
        .collect();
    let units = |tag: &Tag| attribute_of(tag, "w")?.parse::<f64>().ok();
    let grid = find_all(open, "gridCol")?;
    let widths: Option<Vec<f64>> = grid.iter().map(|column| units(&column.tag)).collect();
    let widths = widths.filter(|it| rows.iter().all(|(old, _)| cells_in(old) == it.len()));
    let Some(widths) = widths else { return Ok(Some((Changed { like, scale: 1.0 }, open.into()))) };
    let (before, now) = (
        widths.iter().sum::<f64>().max(1.0),
        like.iter().map(|it| widths[*it]).sum::<f64>().max(1.0),
    );
    let scale = (before / now).min(1.0);
    let columns: String = like.iter().map(|it| scaled(&grid[*it].tag, scale)).collect();
    let open = replace(open, "tblGrid", |grid| {
        // Behind the columns can be those from before a change that somebody tracked.
        Ok::<_, Unreadable>(Some(grid.tag.clone().around(&columns)))
    })?;
    let open = replace(&open, "tblW", |width| {
        let is_exact = attribute_of(&width.tag, "type") == Some("dxa");
        Ok::<_, Unreadable>(is_exact.then(|| scaled(&width.tag, now * scale / before)))
    })?;
    Ok(Some((Changed { like, scale }, open)))
}

/// An element with a width that is so many times as large.
pub fn scaled(tag: &Tag, scale: f64) -> String {
    let mut tag = tag.clone();
    for (name, value) in &mut tag.attributes {
        if os_office::xml::local(name) != "w" {
            continue;
        }
        if let Ok(width) = value.parse::<f64>() {
            *value = format!("{:.0}", width * scale);
        }
    }
    tag.around("")
}

/// A cell with another width.
pub fn scaled_cell(raw: &str, scale: f64) -> Result<String, Refused> {
    let props = child(inner_of(raw)?, "tcPr")?;
    let width = props.map(|props| child(props.inner, "tcW")).transpose()?.flatten();
    let Some(width) = width.filter(|_| scale != 1.0) else { return Ok(raw.into()) };
    let start = crate::flow::offset(raw, width.raw);
    Ok([&raw[..start], &scaled(&width.tag, scale), &raw[start + width.raw.len()..]].concat())
}

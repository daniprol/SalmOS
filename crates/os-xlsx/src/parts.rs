//! Parts of a table in a formula, such as `Prices[Amount]` and `Prices[[#This Row],[Amount]]`. IronCalc gets the cells
//! instead that they stand for. [`crate::open`] gives a name to each table and to each of its columns, so nothing
//! else is needed here.

use std::collections::HashMap;

use crate::{Area, Name, Place, quoted};

/// The cells of tables: by `prices[amount]`, `prices` for all rows with data and `prices[#all]` for the whole table.
pub struct Parts<'n> {
    areas: HashMap<String, (&'n str, Area)>,
}

/// Which rows of a table.
#[derive(Clone, Copy, PartialEq)]
enum Rows {
    Data,
    /// The names of the columns and the data.
    NoTotals,
    All,
    Headers,
    Totals,
    This,
}

impl<'n> Parts<'n> {
    pub fn new(names: &'n [Name]) -> Self {
        let area = |name: &'n Name| {
            let (sheet, cells) = name.formula.rsplit_once('!')?;
            Some((name.name.to_lowercase(), (sheet, Area::parse(&cells.replace('$', ""))?)))
        };
        Parts { areas: names.iter().filter_map(area).collect() }
    }

    /// The cells for a part of a table, in a formula at `at` on `sheet`. `None` when it is something else.
    pub fn cells(&self, part: &str, sheet: &str, at: Place) -> Option<String> {
        let part = part.to_lowercase();
        let (table, inside) = part.split_at(part.find('[')?);
        let table = if table.is_empty() { self.table_at(sheet, at)? } else { table };
        let (rows, columns) = parsed(inside)?;
        let (sheet, all) = self.areas.get(&format!("{table}[#all]"))?;
        let (_, data) = self.areas.get(table)?;
        let mut cells = match rows {
            Rows::Data => *data,
            Rows::NoTotals => Area::new(all.first, data.last),
            Rows::All => *all,
            Rows::Headers => {
                Area::new(all.first, Place::new(data.first.row.checked_sub(1)?, all.last.column))
            }
            Rows::Totals => Area::new(Place::new(data.last.row + 1, all.first.column), all.last),
            Rows::This if (data.first.row..=data.last.row).contains(&at.row) => {
                Area::new(Place::new(at.row, all.first.column), Place::new(at.row, all.last.column))
            }
            Rows::This => return Some("#VALUE!".into()),
        };
        if let Some((first, last)) = columns {
            let column =
                |name: &str| Some(self.areas.get(&format!("{table}[{name}]"))?.1.first.column);
            (cells.first.column, cells.last.column) = (column(first)?, column(last)?);
        }
        let is_there = cells.last.row <= all.last.row && cells.first.row >= all.first.row;
        is_there.then(|| format!("{sheet}!{}", cells.fixed()))
    }

    /// The name of the table around a cell.
    fn table_at(&self, sheet: &str, at: Place) -> Option<&str> {
        let sheet = quoted(sheet);
        let mut areas = self.areas.iter();
        areas.find_map(|(name, (of, area))| {
            name.strip_suffix("[#all]").filter(|_| *of == sheet && area.has(at))
        })
    }
}

/// Reads `[amount]`, `[@amount]` or `[[#this row],[amount]:[price]]`: the rows, and the first and the last column.
fn parsed(inside: &str) -> Option<(Rows, Option<(&str, &str)>)> {
    let inside = inside.strip_prefix('[')?.strip_suffix(']')?;
    let (mut which, inside) = match inside.strip_prefix('@') {
        Some("") => return Some((Rows::This, None)),
        Some(columns) => (Rows::This, columns),
        None => (Rows::Data, inside),
    };
    let mut columns = None;
    let items = if inside.starts_with('[') { items(inside)? } else { vec![(inside, false)] };
    for (name, is_after_colon) in items {
        match (rows(name), columns) {
            (Some(Rows::Data), _) if which == Rows::Headers => which = Rows::NoTotals,
            (Some(rows), _) => which = rows,
            (None, Some((first, _))) if is_after_colon => columns = Some((first, name)),
            (None, _) => columns = Some((name, name)),
        }
    }
    Some((which, columns))
}

/// Reads `[a],[b]:[c]`, and says for each of them whether a colon is before it.
fn items(mut rest: &str) -> Option<Vec<(&str, bool)>> {
    let (mut items, mut is_after_colon) = (Vec::new(), false);
    loop {
        let (name, after) = rest.trim_start().strip_prefix('[')?.split_once(']')?;
        items.push((name, is_after_colon));
        let after = after.trim_start();
        if after.is_empty() {
            return Some(items);
        }
        is_after_colon = after.starts_with(':');
        rest = after.strip_prefix([':', ','])?;
    }
}

fn rows(name: &str) -> Option<Rows> {
    Some(match name {
        "#data" => Rows::Data,
        "#all" => Rows::All,
        "#headers" => Rows::Headers,
        "#totals" => Rows::Totals,
        "#this row" => Rows::This,
        _ => return None,
    })
}

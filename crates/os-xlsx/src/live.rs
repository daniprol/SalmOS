//! Calculates the cells of a table that is on a screen. Nothing here is about a file: a table can also come from
//! somewhere else, and can be calculated after every change.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use ironcalc::base::Model;
use ironcalc::base::cell::CellValue;
use ironcalc::base::types::{Cell, FormulaValue, SpillValue};

use crate::formula::{Found, rewrite};
use crate::parts::Parts;
use crate::typed;
use crate::{Content, Name, Place};

/// A sheet with the cells that have something, in any order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    pub name: String,
    pub cells: Vec<TableCell>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableCell {
    pub at: Place,
    pub content: Content,
    /// Such as `0.00%`. Without one, a formula takes the format of the cells that it is about.
    pub format: Option<String>,
}

/// What a cell shows. Only for formulas, for the cells that they fill, and for numbers with a format.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub at: Place,
    pub content: Content,
    /// The content in its format, such as `12.50 €`.
    pub text: String,
}

const LOCALE: &str = "en";
/// How many names can stand for each other.
const MOST_NAMES: usize = 8;
const LONGEST: usize = 100_000;

/// What names stand for, by name in small letters.
type Names<'n> = HashMap<String, &'n str>;

/// What the cells of each of these tables show, in the same order. `timezone` is for `TODAY()`, such as
/// `Europe/Madrid`. `None` when IronCalc can't do it at all.
pub fn calculate(tables: &[Table], names: &[Name], timezone: &str) -> Option<Vec<Vec<Shown>>> {
    // It panics on some formulas.
    catch_unwind(AssertUnwindSafe(|| run(tables, names, timezone))).ok()?
}

fn run(tables: &[Table], names: &[Name], timezone: &str) -> Option<Vec<Vec<Shown>>> {
    let mut model = Model::new_empty("table", LOCALE, timezone, LOCALE)
        .or_else(|_| Model::new_empty("table", LOCALE, "UTC", LOCALE))
        .ok()?;
    for (index, table) in tables.iter().enumerate() {
        let is_named = match index {
            0 => model.rename_sheet_by_index(0, &table.name),
            _ => model.add_sheet(&table.name),
        };
        // It has more rules for names. Without this name, only the formulas about this sheet don't work.
        if is_named.is_err() && index > 0 {
            model.new_sheet();
        }
    }
    let mut unknown = HashMap::new();
    for name in names {
        let sheet = name.sheet.and_then(|sheet| u32::try_from(sheet).ok());
        if model.new_defined_name(&name.name, sheet, &name.formula).is_err() {
            unknown.insert(name.name.to_lowercase(), name.formula.as_str());
        }
    }
    let parts = Parts::new(names);
    for (sheet, table) in (0..).zip(tables) {
        for cell in &table.cells {
            let part = |name: &str| parts.cells(name, &table.name, cell.at);
            // A cell that IronCalc refuses stays empty, and the others are still right.
            let _ = put(&mut model, sheet, cell, &unknown, &part);
        }
    }
    model.evaluate();
    Some((0..).zip(tables).map(|(sheet, _)| shown_in(&model, sheet)).collect())
}

fn put(
    model: &mut Model,
    sheet: u32,
    cell: &TableCell,
    names: &Names,
    part: &dyn Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let (row, column) = numbers(cell.at).ok_or("no such cell")?;
    match &cell.content {
        Content::Empty => return Ok(()),
        Content::Number(number) => model.update_cell_with_number(sheet, row, column, *number)?,
        Content::Text(text) => model.update_cell_with_text(sheet, row, column, text)?,
        Content::Bool(is_true) => model.update_cell_with_bool(sheet, row, column, *is_true)?,
        Content::Error(error) => model.set_user_input(sheet, row, column, error.clone())?,
        // Among others, thousands of brackets are not complete. They would end this program.
        Content::Formula(formula) => {
            let formula = without_names(formula, names, part);
            let is_complete = typed::is_complete(&formula);
            let words = if is_complete { format!("={formula}") } else { "#ERROR!".into() };
            model.set_user_input(sheet, row, column, words)?;
        }
    }
    if let Some(format) = &cell.format {
        let mut style = model.get_style_for_cell(sheet, row, column)?;
        style.num_fmt.clone_from(format);
        model.set_cell_style(sheet, row, column, &style)?;
    }
    Ok(())
}

/// IronCalc only knows names for cells. All others are replaced by what they stand for, and so are parts of tables.
fn without_names(formula: &str, names: &Names, part: &dyn Fn(&str) -> Option<String>) -> String {
    let mut formula = formula.to_string();
    for _ in 0..MOST_NAMES {
        let mut has_found = false;
        let new = rewrite(&formula, &mut |found| {
            let Found::Name(_, name) = found else { return None };
            let formula = names.get(&name.to_lowercase()).map(|formula| format!("({formula})"));
            let formula = part(name).or(formula)?;
            has_found = true;
            Some(formula)
        });
        // A name can be about itself, and then this would never end.
        if !has_found || new.len() > LONGEST {
            break;
        }
        formula = new;
    }
    formula
}

fn shown_in(model: &Model, sheet: u32) -> Vec<Shown> {
    let Ok(worksheet) = model.workbook.worksheet(sheet) else { return Vec::new() };
    let mut shown = Vec::new();
    for (row, column, cell) in worksheet.sheet_data.cells() {
        let is_result = matches!(
            cell.as_ref(),
            Cell::CellFormula { .. }
                | Cell::ArrayFormula { .. }
                | Cell::SpillCell { .. }
                | Cell::ErrorCell { .. }
        );
        let at = u32::try_from(row - 1).ok().zip(u32::try_from(column - 1).ok());
        let Some(at) = at.map(|(row, column)| Place::new(row, column)) else { continue };
        if !is_result && cell.get_style() == 0 {
            continue;
        }
        let Ok(value) = model.get_cell_value_by_index(sheet, row, column) else { continue };
        let Ok(text) = model.get_formatted_cell_value(sheet, row, column) else { continue };
        let content = match value {
            CellValue::None => Content::Empty,
            CellValue::Number(number) => Content::Number(number),
            CellValue::Boolean(is_true) => Content::Bool(is_true),
            CellValue::String(text) if is_error(&cell) => Content::Error(text),
            CellValue::String(text) => Content::Text(text),
        };
        if is_result || matches!(content, Content::Number(_)) {
            shown.push(Shown { at, content, text });
        }
    }
    shown
}

/// IronCalc gives an error as its words, like a text.
fn is_error(cell: &Cell) -> bool {
    match cell {
        Cell::CellFormula { v, .. } | Cell::ArrayFormula { v, .. } => {
            matches!(v, FormulaValue::Error { .. })
        }
        Cell::SpillCell { v, .. } => matches!(v, SpillValue::Error(_)),
        Cell::ErrorCell { .. } => true,
        _ => false,
    }
}

/// The row and the column as IronCalc counts them.
fn numbers(at: Place) -> Option<(i32, i32)> {
    Some((i32::try_from(at.row).ok()? + 1, i32::try_from(at.column).ok()? + 1))
}

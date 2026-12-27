//! Asks IronCalc for the results of all formulas. It reads the file for itself, so it sees what others will see.

use std::collections::HashMap;

use crate::Content;
use crate::place::{Area, Place};

/// What IronCalc knows about the formulas of a file, by sheet.
pub type Results = HashMap<String, HashMap<Place, Outcome>>;

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// `None` when it can't calculate this formula.
    pub content: Option<Content>,
    /// The cells that a formula fills, when it can fill more than its own.
    pub fills: Option<Area>,
}

/// Without IronCalc in this program, Excel has to do it.
#[cfg(not(feature = "calculator"))]
pub fn calculate(_: &[u8]) -> Option<Results> {
    None
}

#[cfg(feature = "calculator")]
pub use with_ironcalc::calculate;

#[cfg(feature = "calculator")]
mod with_ironcalc {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use ironcalc::base::Model;
    use ironcalc::base::expressions::token::Error;
    use ironcalc::base::types::{Cell, FormulaValue, SpillValue};
    use ironcalc::import::load_from_xlsx_bytes;

    use super::{Area, Content, HashMap, Outcome, Place, Results};

    /// `None` when IronCalc can't read the file at all.
    pub fn calculate(file: &[u8]) -> Option<Results> {
        // It panics on some files, and that must not take the changes of the person along.
        catch_unwind(AssertUnwindSafe(|| run(file))).ok()?
    }

    fn run(file: &[u8]) -> Option<Results> {
        let mut workbook = load_from_xlsx_bytes(file, "file", "en", "UTC").ok()?;
        // Colours by rule are not needed here, and some take minutes.
        workbook.worksheets.iter_mut().for_each(|sheet| sheet.conditional_formatting.clear());
        let mut model = Model::from_workbook(workbook, "en").ok()?;
        model.evaluate();
        let sheets = model.workbook.worksheets.iter().map(|sheet| {
            let mut results = HashMap::new();
            for (row, column, cell) in sheet.sheet_data.cells() {
                let (Ok(row), Ok(column)) = (u32::try_from(row - 1), u32::try_from(column - 1))
                else {
                    continue;
                };
                let at = Place::new(row, column);
                let outcome = match cell.as_ref() {
                    Cell::CellFormula { v, .. } => Outcome { content: of_formula(v), fills: None },
                    Cell::ArrayFormula { v, r: (width, height), .. } => {
                        let last = Place::new(
                            row + (*height).max(1) as u32 - 1,
                            column + (*width).max(1) as u32 - 1,
                        );
                        Outcome { content: of_formula(v), fills: Some(Area::new(at, last)) }
                    }
                    Cell::SpillCell { v, .. } => Outcome {
                        content: match v {
                            SpillValue::Boolean(is_true) => Some(Content::Bool(*is_true)),
                            SpillValue::Number(number) => Some(Content::Number(*number)),
                            SpillValue::Text(text) => Some(Content::Text(text.clone())),
                            SpillValue::Error(error) => of_error(error),
                        },
                        fills: None,
                    },
                    _ => continue,
                };
                results.insert(at, outcome);
            }
            (sheet.name.clone(), results)
        });
        Some(sheets.collect())
    }

    fn of_formula(value: &FormulaValue) -> Option<Content> {
        match value {
            FormulaValue::Unevaluated => None,
            FormulaValue::Boolean(is_true) => Some(Content::Bool(*is_true)),
            FormulaValue::Number(number) => number.is_finite().then_some(Content::Number(*number)),
            FormulaValue::Text(text) => Some(Content::Text(text.clone())),
            FormulaValue::Error { ei, .. } => of_error(ei),
        }
    }

    /// Some errors are about IronCalc and not about the formula.
    fn of_error(error: &Error) -> Option<Content> {
        match error {
            Error::NAME
            | Error::ERROR
            | Error::NIMPL
            | Error::CIRC
            | Error::SPILL
            | Error::CALC => None,
            error => Some(Content::Error(error.to_string())),
        }
    }
}

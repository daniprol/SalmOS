//! Changes one value of a part, such as a formula or a list of areas.

use super::Change;
use super::rules::{self, Kind};
use super::walk::Walk;
use crate::formula::{Found, LOST, found_in, rewrite};
use crate::package::broken;
use crate::place::{Axis, Place, Shift, parse_column, parse_row};
use crate::reference::{Reference, quoted, same_sheet};
use crate::{Refused, Whole, xml};

impl Walk<'_> {
    /// The new value, or nothing when its cells are gone.
    pub fn value(&self, kind: Kind, old: &str) -> Result<Option<String>, Refused> {
        let line = |shift: &Shift, behind: u32| {
            let old = parse_row(old).ok_or_else(|| broken("a row has no number"))?;
            Ok(shift.position(old + behind).map(|new| (new + 1 - behind).to_string()))
        };
        match kind {
            Kind::Formula | Kind::RuleFormula | Kind::NameFormula => {
                self.formula(kind, old).map(Some)
            }
            Kind::Sheet => Ok(Some(match self.change {
                Change::Rename { from, to } if same_sheet(from, old) => to.clone(),
                Change::Remove { sheet, .. } if same_sheet(sheet, old) => {
                    return Err(Refused::Cuts(Whole::Pivot));
                }
                _ => old.into(),
            })),
            Kind::Areas => self.areas(old),
            // A break is behind a row, so it goes along with the next one.
            Kind::Row | Kind::BreakRow | Kind::BreakColumn => match (self.own_shift(), kind) {
                (Some(shift), Kind::Row) if shift.axis == Axis::Rows => line(shift, 0),
                (Some(shift), Kind::BreakRow) if shift.axis == Axis::Rows => line(shift, 1),
                (Some(shift), Kind::BreakColumn) if shift.axis == Axis::Columns => line(shift, 1),
                _ => Ok(Some(old.into())),
            },
        }
    }

    /// `old` has one area or several.
    pub fn areas(&self, old: &str) -> Result<Option<String>, Refused> {
        let Some(shift) = self.own_shift() else { return Ok(Some(old.into())) };
        if let Some(cell) = Place::parse(old) {
            return Ok(shift.place(cell).map(|cell| cell.to_string()));
        }
        let mut areas = Vec::new();
        for area in old.split_whitespace() {
            let found = found_in(area);
            let [Found::Reference(area)] = found.as_slice() else {
                return Err(broken(format!("`{area}` is no area")));
            };
            areas.extend(area.shifted(shift).map(|area| area.write()));
        }
        Ok((!areas.is_empty()).then(|| areas.join(" ")))
    }

    fn formula(&self, kind: Kind, old: &str) -> Result<String, Refused> {
        let special = |reference: &Reference| {
            let Change::Shift { sheet, shift } = self.change else { return None };
            let is_here = reference.is_on(sheet, self.home);
            match (kind, &self.rule) {
                (Kind::RuleFormula, Some(rule)) => {
                    Some(reference.shifted_in_rule(is_here.then_some(shift), rule))
                }
                (Kind::NameFormula, _) if is_here => Some(reference.shifted_in_name(shift)),
                _ => None,
            }
        };
        let new = rewritten(old, self.home, self.change, special);
        new.ok_or(Refused::Cuts(Whole::ManySheets))
    }

    /// Refuses a reference in a place that nobody knows, because it would be wrong afterwards.
    pub fn look_for_unknown(&self, element: &str, key: &str, value: &str) -> Result<(), Refused> {
        if value.len() > 100 || rules::NAMES.contains(&xml::local(key)) {
            return Ok(());
        }
        let could_be = value.bytes().any(|b| b.is_ascii_digit())
            && value.starts_with(|c: char| c == '$' || c == '\'' || c.is_alphabetic())
            && (value.contains('!') || (self.own_shift().is_some() && is_place(value)));
        if !could_be {
            return Ok(());
        }
        let sheet = match self.change {
            Change::Shift { sheet, .. } | Change::Remove { sheet, .. } => sheet,
            Change::Rename { from, .. } => from,
        };
        let is_ours = |found: &Found| match found {
            Found::Reference(reference) => reference.is_on(sheet, self.home),
            _ => false,
        };
        match found_in(value).as_slice() {
            [found] if is_ours(found) => Err(Refused::Unknown(format!("{element} {key}"))),
            _ => Ok(()),
        }
    }
}

/// The formula of a cell on the sheet `home` after a change somewhere. Nothing when it is about several sheets at once,
/// as `Jan:Dec!B2` is.
pub fn formula_after(formula: &str, home: &str, change: &Change) -> Option<String> {
    rewritten(formula, Some(home), change, |_| None)
}

/// `special` says where a reference goes when that is different from the formula of a cell.
fn rewritten(
    old: &str,
    home: Option<&str>,
    change: &Change,
    special: impl Fn(&Reference) -> Option<Option<Reference>>,
) -> Option<String> {
    let mut are_many = false;
    let new = rewrite(old, &mut |found| match (found, change) {
        (Found::ManySheets, _) => {
            are_many = true;
            None
        }
        (Found::Reference(old), Change::Shift { sheet, shift }) => {
            let new = match special(old) {
                Some(new) => new,
                None if old.is_on(sheet, home) => old.shifted(shift),
                None => return None,
            };
            (new.as_ref() != Some(old)).then(|| write_or_lost(old, new))
        }
        (Found::Reference(old), Change::Rename { from, to }) => {
            let is_it = old.sheet.as_ref().is_some_and(|sheet| same_sheet(sheet, from));
            is_it.then(|| Reference { sheet: Some(to.clone()), ..old.clone() }.write())
        }
        (Found::Name(Some(sheet), name), Change::Rename { from, to }) => {
            same_sheet(sheet, from).then(|| format!("{}!{name}", quoted(to)))
        }
        (Found::Reference(Reference { sheet: Some(on), .. }), Change::Remove { sheet, .. })
        | (Found::Name(Some(on), _), Change::Remove { sheet, .. }) => {
            same_sheet(on, sheet).then(|| LOST.into())
        }
        (Found::Name(None, name), Change::Remove { tables, .. }) => {
            let table = name.split('[').next().unwrap_or_default();
            tables.iter().any(|other| same_sheet(other, table)).then(|| LOST.into())
        }
        _ => None,
    });
    (!are_many).then_some(new)
}

fn write_or_lost(old: &Reference, new: Option<Reference>) -> String {
    match (new, &old.sheet) {
        (Some(new), _) => new.write(),
        (None, Some(sheet)) => format!("{}!{LOST}", quoted(sheet)),
        (None, None) => LOST.into(),
    }
}

/// Whether it is written like `$B$3` or `B3:C5`, in large letters.
fn is_place(text: &str) -> bool {
    text.split(':').all(|cell| {
        let cell = cell.replace('$', "");
        let letters = cell.bytes().take_while(u8::is_ascii_uppercase).count();
        parse_column(&cell[..letters]).is_some() && parse_row(&cell[letters..]).is_some()
    })
}

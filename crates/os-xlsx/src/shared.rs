//! Formulas that many cells share. Excel writes the formula only into the first one, and the others say "the
//! same as number 3, from where I am".

use std::collections::HashMap;

use crate::broken;
use crate::cell::{Cell, each};
use crate::formula::translate;
use crate::package::MAX_PART;
use crate::place::{Area, Place};
use crate::{Refused, xml};

/// The areas with one formula for all of their cells, which can only change together.
pub fn filled_areas(xml: &str) -> Result<Vec<Area>, Refused> {
    let mut areas = Vec::new();
    each(xml, |cell| {
        if let Some(formula) = &cell.formula
            && matches!(formula.tag.get("t"), Some("array" | "dataTable"))
        {
            let area = formula.tag.get("ref").and_then(Area::parse);
            areas.push(area.ok_or_else(|| broken("a formula has no area"))?);
        }
        Ok(())
    })?;
    Ok(areas)
}

/// Whether other cells have their formula from one that `is_it` names.
pub fn has_origin(xml: &str, is_it: impl Fn(Place) -> bool) -> Result<bool, Refused> {
    let mut found = false;
    each(xml, |cell| {
        found |= is_it(cell.at) && origin(&cell)?.is_some();
        Ok(())
    })?;
    Ok(found)
}

/// The number and the text of the formula that starts here for several cells.
fn origin(cell: &Cell) -> Result<Option<(String, String)>, Refused> {
    let Some(formula) = &cell.formula else { return Ok(None) };
    let text = xml::text(formula.inner)?;
    let is_origin = formula.tag.get("t") == Some("shared") && !text.is_empty();
    // A cell in the middle can have the text too. The first one counts, which has the area.
    let number = formula.tag.get("si").filter(|_| is_origin && formula.tag.get("ref").is_some());
    Ok(number.map(|number| (number.to_string(), text)))
}

/// The sheet with a formula of its own in every cell.
pub fn unshare(xml: &str) -> Result<String, Refused> {
    let mut origins: HashMap<String, (Place, String)> = HashMap::new();
    let mut own: HashMap<Place, String> = HashMap::new();
    let mut places = Vec::new();
    let mut size = xml.len();
    each(xml, |cell| {
        places.extend(cell.formula.as_ref().map(|_| cell.at));
        if let Some((number, text)) = origin(&cell)? {
            origins.insert(number, (cell.at, text));
        }
        let Some(formula) = cell.formula.filter(|formula| formula.tag.get("t") == Some("shared"))
        else {
            return Ok(());
        };
        let origin = formula.tag.get("si").and_then(|number| origins.get(number));
        let (from, text) = origin.ok_or_else(|| broken("a shared formula is missing"))?;
        let text = translate(text, *from, cell.at);
        // A small file can say "the same" a million times about a long formula.
        size += text.len();
        if size as u64 > MAX_PART {
            return Err(Refused::TooLarge);
        }
        own.insert(cell.at, text);
        Ok(())
    })?;
    if own.is_empty() {
        return Ok(xml.into());
    }
    // Cells can leave out where they are, so this counts along.
    let mut places = places.into_iter();
    xml::replace(xml, "f", |formula| {
        let Some(text) = places.next().and_then(|at| own.get(&at)) else { return Ok(None) };
        let mut tag = formula.tag.clone();
        for name in ["t", "si", "ref"] {
            tag.remove(name);
        }
        Ok(Some(tag.around(&xml::escaped(text))))
    })
}

//! Pictures, charts and buttons hang on the cells at two of their corners. In files these corners count from 0,
//! each with a distance from the start of its row or column.

use crate::broken;
use crate::place::{Axis, Shift};
use crate::xml::{self, Element, find_all};
use crate::{Refused, Whole};

pub fn is_anchor(name: &str) -> bool {
    // `anchor` is around the place of a button, and `shape` is the picture of one or of a comment.
    matches!(name, "twoCellAnchor" | "oneCellAnchor" | "anchor" | "shape")
}

/// What the person has chosen for the object.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    MoveAndSize,
    Move,
    Stay,
}

/// The element after `shift`. It is empty when its cell is gone and it belongs to that.
pub fn shift(element: &Element, shift: &Shift) -> Result<String, Refused> {
    let name = xml::local(&element.tag.name);
    if name == "shape" {
        return shape(element, shift);
    }
    let is_on = |name| matches!(element.tag.get(name), Some("1" | "true"));
    let way = match (name, element.tag.get("editAs")) {
        ("oneCellAnchor", _) | (_, Some("oneCell")) => Way::Move,
        (_, Some("absolute")) => Way::Stay,
        ("anchor", _) if is_on("moveWithCells") && is_on("sizeWithCells") => Way::MoveAndSize,
        ("anchor", _) if is_on("moveWithCells") => Way::Move,
        ("anchor", _) if find_all(element.inner, "from")?.is_empty() => {
            return Ok(element.raw.into());
        }
        ("anchor", _) => Way::Stay,
        _ => Way::MoveAndSize,
    };
    let line = match shift.axis {
        Axis::Rows => "row",
        Axis::Columns => "col",
    };
    let corner = |name| -> Result<Option<Corner>, Refused> {
        let Some(corner) = find_all(element.inner, name)?.into_iter().next() else {
            return Ok(None);
        };
        let at = find_all(corner.inner, line)?.first().map(|line| xml::text(line.inner));
        let at = at.ok_or_else(|| broken("a drawing has no place"))??;
        let at = at.trim().parse().map_err(|_| broken("a drawing has no place"))?;
        Ok(Some(Corner { at, is_cut: false }))
    };
    let from = corner("from")?.ok_or_else(|| broken("a drawing has no place"))?;
    let to = corner("to")?;
    let (new_from, new_to) = move_corners(from, to, way, shift)?;
    let mut raw = element.raw.to_string();
    for (name, old, new) in [("from", Some(from), Some(new_from)), ("to", to, new_to)] {
        let (Some(old), Some(new)) = (old, new) else { continue };
        if old != new {
            let inner = find_all(&raw, name)?.first().map_or("", |corner| corner.inner);
            let mut inner = replace_first(inner, line, |_| Some(new.at.to_string()))?;
            if new.is_cut {
                inner = replace_first(&inner, &format!("{line}Off"), |_| Some("0".into()))?;
            }
            raw = replace_first(&raw, name, |_| Some(inner.clone()))?;
        }
    }
    Ok(raw)
}

/// A corner of a drawing on the axis of the shift.
#[derive(Clone, Copy, PartialEq)]
struct Corner {
    at: u32,
    /// Its row or column is gone, so it is at the start of the next one now.
    is_cut: bool,
}

fn move_corners(
    from: Corner,
    to: Option<Corner>,
    way: Way,
    shift: &Shift,
) -> Result<(Corner, Option<Corner>), Refused> {
    let go = |corner: Corner| match shift.position(corner.at) {
        Some(at) => Ok(Corner { at, is_cut: false }),
        None if shift.removes => Ok(Corner { at: shift.at, is_cut: true }),
        None => Err(Refused::NoRoom),
    };
    if way == Way::Stay {
        return Ok((from, to));
    }
    let new_from = go(from)?;
    let Some(to) = to else { return Ok((new_from, None)) };
    if way == Way::Move {
        let at = (to.at + new_from.at).saturating_sub(from.at);
        return Ok((new_from, Some(Corner { at, is_cut: false })));
    }
    let new_to = go(to)?;
    if new_from.is_cut && new_to.is_cut {
        // Nothing would be left of it to see.
        return Err(Refused::Cuts(Whole::Drawing));
    }
    Ok((new_from, Some(new_to)))
}

/// A comment or a button in the old way of drawing, which Excel still writes for them.
fn shape(element: &Element, shift: &Shift) -> Result<String, Refused> {
    let text = |name: &str| -> Result<Option<String>, Refused> {
        Ok(find_all(element.inner, name)?
            .first()
            .map(|found| xml::text(found.inner))
            .transpose()?)
    };
    let has = |name: &str| find_all(element.inner, name).map(|found| !found.is_empty());
    let (line, first) = match shift.axis {
        Axis::Rows => ("Row", 2),
        Axis::Columns => ("Column", 0),
    };
    let mut raw = element.raw.to_string();
    // Only a comment names its cell, and stays beside it.
    let cell = text(line)?.and_then(|line| line.trim().parse::<u32>().ok());
    let mut way = match (has("MoveWithCells")?, has("SizeWithCells")?) {
        // They mean the opposite of their names.
        (true, _) => Way::Stay,
        (_, true) => Way::Move,
        _ => Way::MoveAndSize,
    };
    if let Some(cell) = cell {
        let Some(new) = shift.position(cell) else { return Ok(String::new()) };
        raw = replace_first(&raw, line, |_| Some(new.to_string()))?;
        way = if new == cell { Way::Stay } else { Way::Move };
    }
    let Some(anchor) = text("Anchor")? else { return Ok(raw) };
    let numbers: Result<Vec<u32>, _> = anchor.split(',').map(|n| n.trim().parse()).collect();
    let mut numbers = numbers.map_err(|_| broken("a drawing has no place"))?;
    if numbers.len() != 8 {
        return Err(broken("a drawing has no place"));
    }
    let corner = |at| Corner { at, is_cut: false };
    let (from, to) = match (cell, shift.removes) {
        // The box begins above its cell, and must not be cut when only the row there goes.
        (Some(cell), _) if way == Way::Move => {
            let new = shift.position(cell).unwrap_or(cell);
            let go = |at: u32| corner((at + new).saturating_sub(cell));
            (go(numbers[first]), Some(go(numbers[first + 4])))
        }
        _ => move_corners(corner(numbers[first]), Some(corner(numbers[first + 4])), way, shift)?,
    };
    numbers[first] = from.at;
    if from.is_cut {
        numbers[first + 1] = 0;
    }
    if let Some(to) = to {
        numbers[first + 4] = to.at;
        if to.is_cut {
            numbers[first + 5] = 0;
        }
    }
    let anchor: Vec<String> = numbers.iter().map(u32::to_string).collect();
    replace_first(&raw, "Anchor", |_| Some(anchor.join(", ")))
}

/// Gives the first element called `name` another inside.
fn replace_first(
    xml: &str,
    name: &str,
    mut change: impl FnMut(&str) -> Option<String>,
) -> Result<String, Refused> {
    let mut is_done = false;
    xml::replace(xml, name, |element| {
        if std::mem::replace(&mut is_done, true) {
            return Ok(None);
        }
        Ok(change(element.inner).map(|inner| element.tag.clone().around(&inner)))
    })
}

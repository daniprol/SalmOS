//! Goes through a part and changes what the rules name.

use super::rules::{self, Kind};
use super::{Change, drawings, is_about};
use crate::formula::{Found, LOST, found_in};
use crate::package::broken;
use crate::place::{Axis, Place, Shift};
use crate::reference::Rule;
use crate::xml::{self, Element, Kind as Piece, Pieces, Tag};
use crate::{Refused, Whole};

/// A part and what happens to it.
#[derive(Clone, Copy)]
pub struct Walk<'a> {
    pub change: &'a Change,
    /// The sheet that the part belongs to.
    pub home: Option<&'a str>,
    /// Set inside of a rule for many cells.
    pub rule: Option<Rule>,
    /// Inside of a drawing that is in its new place already.
    is_moved: bool,
}

pub fn walk(old: &str, home: Option<&str>, change: &Change) -> Result<String, Refused> {
    let walk = Walk { change, home, rule: None, is_moved: false };
    let mut new = String::with_capacity(old.len());
    walk.elements(old, "", &mut new)?;
    if walk.own_shift().is_some() && new != old {
        for name in rules::NOT_EMPTY {
            let has_nothing = |element: &Element| element.inner.trim().is_empty();
            // Only those that had something before.
            if new.contains(name) {
                new = xml::replace(&new, name, |element| {
                    let is_new = has_nothing(element) && !element.tag.is_empty;
                    Ok(is_new.then(String::new))
                })?;
            }
        }
    }
    Ok(new)
}

impl Walk<'_> {
    /// The shift, when it is on the sheet of this part.
    pub fn own_shift(&self) -> Option<&Shift> {
        match self.change {
            Change::Shift { shift, .. } if self.home.is_some_and(|h| is_about(self.change, h)) => {
                Some(shift)
            }
            _ => None,
        }
    }

    /// Writes the elements in `xml`, which are inside of one called `around`.
    fn elements(&self, xml: &str, around: &str, out: &mut String) -> Result<(), Refused> {
        // The names of the open elements.
        let mut stack: Vec<String> = vec![around.into()];
        let mut pieces = Pieces::new(xml);
        while let Some(piece) = pieces.next()? {
            let name = piece.name().to_string();
            match &piece.kind {
                Piece::Close => {
                    stack.pop();
                    out.push_str(piece.raw);
                }
                Piece::Other => out.push_str(piece.raw),
                Piece::Text => {
                    let [.., around, element] = stack.as_slice() else {
                        out.push_str(piece.raw);
                        continue;
                    };
                    out.push_str(&self.text(around, element, piece.raw)?);
                }
                Piece::Open(_) | Piece::Empty(_) => {
                    let parent = stack.last().map_or("", String::as_str);
                    if self.own_shift().is_some() && rules::VIEWS.contains(&name.as_str()) {
                        out.push_str(pieces.element(&piece)?.raw);
                        continue;
                    }
                    if let Some(shift) = self.own_shift()
                        && !self.is_moved
                        && drawings::is_anchor(&name)
                    {
                        let element = pieces.element(&piece)?;
                        let moved = drawings::shift(&element, shift)?;
                        // What is in it can have formulas, such as the text of a box.
                        Walk { is_moved: true, ..*self }.elements(&moved, parent, out)?;
                        continue;
                    }
                    if self.rule.is_none() && rules::RULES.contains(&name.as_str()) {
                        let element = pieces.element(&piece)?;
                        self.rule(&element, parent, out)?;
                        continue;
                    }
                    let mut tag = Tag::read(&piece)?;
                    match self.tag(parent, &mut tag)? {
                        Tagged::Same => out.push_str(piece.raw),
                        Tagged::New => tag.write(out),
                        Tagged::Gone => {
                            pieces.element(&piece)?;
                            continue;
                        }
                    }
                    if matches!(piece.kind, Piece::Open(_)) {
                        stack.push(name);
                    }
                }
            }
        }
        Ok(())
    }

    /// A rule for all cells of an area. Its formulas count from the first of these cells.
    fn rule(&self, element: &Element, around: &str, out: &mut String) -> Result<(), Refused> {
        let mut inside = *self;
        if let Change::Shift { shift, .. } = self.change {
            let nested = xml::find_all(element.inner, "sqref")?;
            let areas = match (element.tag.get("sqref"), nested.first()) {
                (Some(areas), _) => areas.to_string(),
                (None, Some(areas)) => xml::text(areas.inner)?,
                _ => return Err(broken("a rule has no cells")),
            };
            let new = match self.own_shift() {
                Some(_) => match self.areas(&areas)? {
                    Some(new) => new,
                    None => return Ok(()),
                },
                None => areas.clone(),
            };
            let first = |areas: &str| match found_in(areas).into_iter().next() {
                Some(Found::Reference(area)) => Ok(area.area()),
                _ => Err(broken("a rule has no cells")),
            };
            let [old, new] = [first(&areas)?, first(&new)?];
            let end = |place: Place| {
                let at = place.along(shift.axis);
                (at, self.own_shift().map_or(Some(at), |shift| shift.position(at)))
            };
            let ends = [end(old.first), end(old.last)];
            inside.rule = Some(Rule { axis: shift.axis, ends, first: new.first.along(shift.axis) });
        } else {
            let none = (0, None);
            inside.rule = Some(Rule { axis: Axis::Rows, ends: [none; 2], first: 0 });
        }
        inside.elements(element.raw, around, out)
    }

    fn tag(&self, around: &str, tag: &mut Tag) -> Result<Tagged, Refused> {
        let element = xml::local(&tag.name).to_string();
        // Cells are most of a file, and have only one attribute that matters.
        if element == "c" && self.own_shift().is_none() {
            return Ok(Tagged::Same);
        }
        if element == "col" && around == "cols" {
            return Ok(self.columns(tag));
        }
        let is_elsewhere =
            matches!(element.as_str(), "hyperlink" | "worksheetSource") && tag.relation().is_some();
        let source = tag.get("sheet").map(String::from);
        let mut new = Tagged::Same;
        for number in 0..tag.attributes.len() {
            let (key, old) = &tag.attributes[number];
            let Some(kind) = rules::of_attribute(around, &element, xml::local(key)) else {
                self.look_for_unknown(&element, key, old)?;
                continue;
            };
            let value = match kind {
                Kind::Formula if is_elsewhere => continue,
                Kind::Areas if matches!(element.as_str(), "worksheetSource" | "rangeSet") => {
                    // It names its sheet itself.
                    let Some(source) = source.as_deref().filter(|_| !is_elsewhere) else {
                        continue;
                    };
                    let there = Walk { home: Some(source), ..*self };
                    Some(there.areas(old)?.ok_or(Refused::Cuts(Whole::Pivot))?)
                }
                kind => self.value(kind, old)?,
            };
            match value {
                Some(value) if value == *old => {}
                Some(value) => {
                    tag.attributes[number].1 = value;
                    new = Tagged::New;
                }
                None if rules::GO_ALONG.contains(&element.as_str()) => return Ok(Tagged::Gone),
                // Everything in the sheet is gone.
                None if element == "dimension" => tag.attributes[number].1 = "A1".into(),
                None => return Err(Refused::Unknown(format!("{element} {key}"))),
            }
        }
        if element == "row" && matches!(new, Tagged::New) {
            tag.remove("spans");
        }
        if self.own_shift().is_some_and(|shift| shift.axis == Axis::Columns)
            && element == "row"
            && tag.get("spans").is_some()
        {
            tag.remove("spans");
            new = Tagged::New;
        }
        // The number of things in the list can be another one now. It may be left out.
        if self.own_shift().is_some()
            && rules::NOT_EMPTY.contains(&element.as_str())
            && tag.get("count").is_some()
        {
            tag.remove("count");
            new = Tagged::New;
        }
        Ok(new)
    }

    /// The widths of some columns.
    fn columns(&self, tag: &mut Tag) -> Tagged {
        let Some(shift) = self.own_shift().filter(|shift| shift.axis == Axis::Columns) else {
            return Tagged::Same;
        };
        let number = |name| tag.get(name)?.parse::<u32>().ok()?.checked_sub(1);
        let (Some(first), Some(last)) = (number("min"), number("max")) else { return Tagged::Same };
        let Some((first, last)) = shift.span(first, last) else { return Tagged::Gone };
        tag.set("min", first + 1);
        tag.set("max", last + 1);
        Tagged::New
    }

    fn text(&self, around: &str, element: &str, raw: &str) -> Result<String, Refused> {
        let Some(kind) = rules::of_text(around, element) else {
            if !rules::WORDS.contains(&element) && raw.len() < 40 {
                self.look_for_unknown(element, "", raw.trim())?;
            }
            return Ok(raw.into());
        };
        let old = xml::text(raw)?;
        let new = self.value(kind, &old)?.unwrap_or(LOST.into());
        Ok(if new == old { raw.into() } else { xml::escaped(&new).into_owned() })
    }
}

enum Tagged {
    Same,
    New,
    Gone,
}

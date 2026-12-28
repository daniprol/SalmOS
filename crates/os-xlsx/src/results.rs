//! The saved results of the formulas. A file has them beside each formula, and many programs show them without
//! calculating. So after a change, none may be out of date.
//!
//! A new result is only written where IronCalc has shown that it understands the formula: it had to find the
//! saved result of the original file too. Every other formula that the change can reach loses its saved
//! result, and Excel calculates it when it opens the file. All others keep what Excel has written.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::book::{Book, Sheet};
use crate::calc::{self, Outcome, Results};
use crate::cell::{self, Cell};
use crate::cells::{self, CellEdit, New};
use crate::formula::{Found, found_in};
use crate::moving::{self, Change};
use crate::place::{Area, Place};
use crate::reference::same_sheet;
use crate::styles::Styles;
use crate::{Calculator, Content, Refused, Saved, Step, shared, xml};

/// A cell with a saved result.
type Spot = (String, Place);

/// What IronCalc said about the formulas before the change, at their new places. `None` for those that it got
/// wrong or doesn't know.
type Before = HashMap<Spot, Option<Content>>;

/// Rounds of looking for formulas that depend on others. After that, all of them count.
const MAX_ROUNDS: usize = 50;
/// Larger areas are not looked at cell by cell.
const MANY_CELLS: u64 = 10_000;

/// Brings the results of `book` up to date and writes the file.
pub fn refresh(
    original: &[u8],
    mut book: Book,
    steps: &[Step],
    calculator: Calculator,
) -> Result<Saved, Refused> {
    let calculate = |file: &[u8]| match calculator {
        Calculator::IronCalc => calc::calculate(file).unwrap_or_default(),
        Calculator::Excel => Results::new(),
    };
    let before = before(original, &calculate(original), steps)?;
    let mut edits = BTreeMap::new();
    let has_formulas = !before.is_empty() || steps.iter().any(is_new_formula);
    if has_formulas {
        book.calculate_on_opening()?;
        book.forget_calculation_order()?;
        let file = book.package.finish()?;
        edits = new_results(&mut book, &calculate(&file), &before, steps)?;
    }
    let (mut results, mut left_to_excel) = (0, 0);
    for (part, edits) in edits {
        let xml = book.package.read(&part)?;
        let mut styles = Styles::read(&mut book)?;
        book.package.write(&part, cells::write(&xml, &edits, &mut styles)?)?;
        let is_known = |edit: &&CellEdit| matches!(edit.new, Some(New::Result(Some(_))));
        let known = edits.values().filter(is_known).count();
        results += known;
        left_to_excel += edits.len() - known;
    }
    Ok(Saved { bytes: book.package.finish()?, results, left_to_excel })
}

fn is_new_formula(step: &Step) -> bool {
    matches!(step, Step::Set { content: Content::Formula(_), .. })
}

/// Calls `see` for every cell with a formula, and for those that are filled by one. The area is that of the
/// formula, when it fills several cells.
fn each_result<'a>(
    xml: &'a str,
    mut see: impl FnMut(Cell<'a>, Option<Area>),
) -> Result<(), Refused> {
    let filled = shared::filled_areas(xml)?;
    cell::each(xml, |cell| {
        let area = filled.iter().find(|area| area.has(cell.at)).copied();
        if cell.formula.is_some() || area.is_some() {
            see(cell, area);
        }
        Ok(())
    })
}

fn before(original: &[u8], results: &Results, steps: &[Step]) -> Result<Before, Refused> {
    let mut book = Book::open(original)?;
    let mut before = Before::new();
    for sheet in book.sheets.clone().into_iter().filter(|sheet| sheet.has_cells) {
        let found = results.get(&sheet.name);
        each_result(&book.package.read(&sheet.part)?, |cell, area| {
            let outcome = found.and_then(|found| found.get(&cell.at));
            let content = outcome.and_then(|outcome| outcome.content.clone());
            let saved = cell.result();
            let is_right = content
                .as_ref()
                .is_some_and(|content| saved.as_ref().is_none_or(|saved| is_same(saved, content)));
            let is_right = is_right && fills_the_same(outcome, &cell, area);
            before.insert((sheet.name.clone(), cell.at), content.filter(|_| is_right));
        })?;
    }
    for step in steps {
        if let Step::Set { sheet, at, .. } = step {
            before.retain(|(name, place), _| place != at || !same_sheet(name, sheet));
        }
        let Some(change) = change_of(step) else { continue };
        before = before
            .into_iter()
            .filter_map(|((sheet, at), content)| {
                Some((moving::follow(&change, &sheet, at)?, content))
            })
            .collect();
    }
    Ok(before)
}

fn change_of(step: &Step) -> Option<Change> {
    match step {
        Step::Shift { sheet, shift } => Some(Change::Shift { sheet: sheet.clone(), shift: *shift }),
        Step::RenameSheet { from, to } => {
            Some(Change::Rename { from: from.clone(), to: to.clone() })
        }
        Step::RemoveSheet { name } => {
            Some(Change::Remove { sheet: name.clone(), tables: Vec::new() })
        }
        _ => None,
    }
}

/// Whether IronCalc fills the same cells as the file says.
fn fills_the_same(outcome: Option<&Outcome>, cell: &Cell, area: Option<Area>) -> bool {
    let is_start = cell.formula.is_some();
    let fills = outcome.and_then(|outcome| outcome.fills);
    area.filter(|area| is_start && area.count() > 1).is_none_or(|area| fills == Some(area))
}

/// The programs round the last digits in different ways.
fn is_same(saved: &Content, other: &Content) -> bool {
    match (saved, other) {
        (Content::Number(a), Content::Number(b)) => {
            let difference = (a - b).abs();
            difference <= 1e-9 * a.abs().max(b.abs()) || difference < 1e-12
        }
        (a, b) => a == b,
    }
}

/// The results that have to change, by the part of the sheet.
fn new_results(
    book: &mut Book,
    after: &Results,
    before: &Before,
    steps: &[Step],
) -> Result<BTreeMap<String, BTreeMap<Place, CellEdit>>, Refused> {
    let mut edits: BTreeMap<String, BTreeMap<Place, CellEdit>> = BTreeMap::new();
    let mut doubtful = Vec::new();
    let mut reached = Reached::by(steps);
    reached.names = names(book)?;
    for sheet in book.sheets.clone().into_iter().filter(|sheet| sheet.has_cells) {
        let found = after.get(&sheet.name);
        let of_sheet = edits.entry(sheet.part.clone()).or_default();
        // The areas that IronCalc fills in another way than the file.
        let mut other_areas: HashSet<Area> = HashSet::new();
        let xml = book.package.read(&sheet.part)?;
        each_result(&xml, |cell, area| {
            let outcome = found.and_then(|found| found.get(&cell.at));
            if !fills_the_same(outcome, &cell, area) {
                other_areas.extend(area);
            }
            let is_lost = area.is_some_and(|area| other_areas.contains(&area));
            let new = outcome.and_then(|outcome| outcome.content.clone()).filter(|_| !is_lost);
            match result_after(&sheet, &cell, area, new, before) {
                ResultAfter::Doubtful(formula) => doubtful.push(formula),
                ResultAfter::Kept => {}
                ResultAfter::Changed(new) => {
                    reached.add(&sheet.name, cell.at);
                    if new.is_some() || cell.value.is_some() {
                        of_sheet.insert(cell.at, New::Result(new).into());
                    }
                }
            }
        })?;
    }
    for formula in reached.follow(doubtful) {
        if formula.has_result {
            let none = New::Result(None).into();
            edits.entry(formula.part).or_default().insert(formula.at, none);
        }
    }
    edits.retain(|_, edits| !edits.is_empty());
    Ok(edits)
}

/// What happens with the saved result of one cell.
enum ResultAfter {
    /// IronCalc got the formula wrong before the change, so only the end says whether the change reaches it.
    Doubtful(Doubtful),
    /// The result stays as it is.
    Kept,
    /// The result is another one now, or `None` when IronCalc doesn't know it.
    Changed(Option<Content>),
}

/// What happens with the saved result of a cell, which IronCalc says is `new` now. `area` is the one that its
/// formula fills.
fn result_after(
    sheet: &Sheet,
    cell: &Cell,
    area: Option<Area>,
    new: Option<Content>,
    before: &Before,
) -> ResultAfter {
    match before.get(&(sheet.name.clone(), cell.at)) {
        Some(None) => {
            let formula = cell.formula.as_ref().filter(|_| area.is_none());
            // What fills an area can depend on more than its text says.
            let text = formula.and_then(|formula| xml::text(formula.inner).ok());
            ResultAfter::Doubtful(Doubtful {
                sheet: sheet.name.clone(),
                part: sheet.part.clone(),
                at: cell.at,
                has_result: cell.value.is_some(),
                names: text.map(|text| found_in(&text)),
            })
        }
        Some(old) if *old == new => ResultAfter::Kept,
        _ => ResultAfter::Changed(new),
    }
}

/// What the names of the workbook stand for, by name in small letters.
fn names(book: &mut Book) -> Result<HashMap<String, Vec<Found>>, Refused> {
    let mut names: HashMap<String, Vec<Found>> = HashMap::new();
    for name in xml::find_all(&book.package.read(&book.workbook)?, "definedName")? {
        // The same name can be there once for each sheet.
        let key = name.tag.get("name").unwrap_or_default().to_lowercase();
        names.entry(key).or_default().extend(found_in(&xml::text(name.inner)?));
    }
    Ok(names)
}

/// A formula that IronCalc doesn't get right.
struct Doubtful {
    sheet: String,
    part: String,
    at: Place,
    has_result: bool,
    /// What it names. `None` when that doesn't say what it depends on.
    names: Option<Vec<Found>>,
}

/// The cells that have something else now, by sheet in small letters.
struct Reached {
    cells: HashMap<String, HashSet<Place>>,
    names: HashMap<String, Vec<Found>>,
    /// Something moved, which can change every formula.
    is_everything: bool,
}

impl Reached {
    fn by(steps: &[Step]) -> Self {
        let mut reached =
            Self { cells: HashMap::new(), names: HashMap::new(), is_everything: false };
        for step in steps {
            match step {
                Step::Set { sheet, at, .. } => reached.add(sheet, *at),
                Step::Merge { sheet, area } if area.count() <= MANY_CELLS => {
                    area.places().for_each(|at| reached.add(sheet, at));
                }
                Step::Merge { .. }
                | Step::Shift { .. }
                | Step::RenameSheet { .. }
                | Step::RemoveSheet { .. } => {
                    reached.is_everything = true;
                }
                Step::Format { .. }
                | Step::Look { .. }
                | Step::Width { .. }
                | Step::AddSheet { .. }
                | Step::Unmerge { .. } => {}
            }
        }
        reached
    }

    fn add(&mut self, sheet: &str, at: Place) {
        self.cells.entry(sheet.to_lowercase()).or_default().insert(at);
    }

    fn has(&self, sheet: &str, area: Area) -> bool {
        let Some(cells) = self.cells.get(&sheet.to_lowercase()) else { return false };
        if area.count() <= MANY_CELLS && area.count() < cells.len() as u64 {
            return area.places().any(|at| cells.contains(&at));
        }
        cells.iter().any(|at| area.has(*at))
    }

    /// Those of `open` that depend on a changed cell, directly or over others.
    fn follow(&mut self, mut open: Vec<Doubtful>) -> Vec<Doubtful> {
        let mut all = Vec::new();
        for _ in 0..MAX_ROUNDS {
            if self.is_everything {
                break;
            }
            let (new, rest): (Vec<_>, Vec<_>) =
                open.into_iter().partition(|formula| self.reaches(formula));
            open = rest;
            if new.is_empty() {
                return all;
            }
            new.iter().for_each(|formula| self.add(&formula.sheet, formula.at));
            all.extend(new);
        }
        all.extend(open);
        all
    }

    fn reaches(&self, formula: &Doubtful) -> bool {
        let Some(names) = &formula.names else { return true };
        names.iter().any(|found| match found {
            Found::Name(_, name) => match self.names.get(&name.to_lowercase()) {
                // A name can stand for a formula with another name. That is not worth a long search.
                Some(names) => names.iter().any(|found| self.reaches_found(formula, found)),
                None => true,
            },
            found => self.reaches_found(formula, found),
        })
    }

    fn reaches_found(&self, formula: &Doubtful, found: &Found) -> bool {
        match found {
            Found::Reference(reference) => {
                let sheet = reference.sheet.as_deref().unwrap_or(&formula.sheet);
                self.has(sheet, reference.area())
            }
            Found::ManySheets | Found::Name(..) => true,
            Found::Function(name) => {
                matches!(name.to_uppercase().as_str(), "INDIRECT" | "OFFSET" | "CELL" | "INFO")
            }
        }
    }
}

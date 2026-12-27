//! A reference to cells in a formula, and what it is after rows or columns came or went.

use crate::place::{Area, Axis, COLUMNS, Place, ROWS, Shift, column_name, parse_column, parse_row};

/// Such as `Sales!$A$1:B2`, `A:C` or `4:4`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    /// Without quotes. `None` for the sheet that the formula is on.
    pub sheet: Option<String>,
    pub first: Corner,
    pub last: Option<Corner>,
}

/// Whole columns have no row, and whole rows no column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    pub row: Option<Line>,
    pub column: Option<Line>,
}

/// A row or a column in a reference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub at: u32,
    /// With a `$`.
    pub is_fixed: bool,
}

impl Reference {
    pub fn is_on(&self, sheet: &str, home: Option<&str>) -> bool {
        self.sheet.as_deref().or(home).is_some_and(|name| same_sheet(name, sheet))
    }

    /// All cells that it means.
    pub fn area(&self) -> Area {
        let last = self.last.unwrap_or(self.first);
        let line = |line: Option<Line>, otherwise| line.map_or(otherwise, |line| line.at);
        Area::new(
            Place::new(line(self.first.row, 0), line(self.first.column, 0)),
            Place::new(line(last.row, ROWS - 1), line(last.column, COLUMNS - 1)),
        )
    }

    /// Where it points after `shift`. `None` when all its cells are gone.
    pub fn shifted(&self, shift: &Shift) -> Option<Self> {
        let mut new = self.clone();
        let Some(first) = new.first.line(shift.axis) else {
            return Some(new);
        };
        match new.last.as_mut().and_then(|last| last.line(shift.axis)) {
            None => first.at = shift.position(first.at)?,
            Some(last) => {
                let (low, high) = if first.at <= last.at { (first, last) } else { (last, first) };
                (low.at, high.at) = shift.span(low.at, high.at)?;
            }
        }
        Some(new)
    }

    /// The same in a rule about many cells, such as a colour for some of them. There a line without `$` means
    /// "as far from me as this". `shift` is `None` when the reference is to another sheet.
    pub fn shifted_in_rule(&self, shift: Option<&Shift>, rule: &Rule) -> Option<Self> {
        let mut new = self.clone();
        let first = new.first.line(rule.axis);
        let last = new.last.as_mut().and_then(|last| last.line(rule.axis));
        if let (Some(first), Some(last)) = (&first, &last)
            && first.is_fixed
            && last.is_fixed
        {
            return shift.map_or(Some(self.clone()), |shift| self.shifted(shift));
        }
        let position = |old| shift.map_or(Some(old), |shift| shift.position(old));
        for line in first.into_iter().chain(last) {
            line.at = match line.is_fixed {
                true => position(line.at)?,
                false => rule.line(line.at, position)?,
            };
        }
        Some(new)
    }

    /// The same in the formula of a name, where a line without `$` counts from the cell that uses the name.
    pub fn shifted_in_name(&self, shift: &Shift) -> Option<Self> {
        let mut new = self.clone();
        let first = new.first.line(shift.axis);
        let last = new.last.as_mut().and_then(|last| last.line(shift.axis));
        let mut lines: Vec<&mut Line> = first.into_iter().chain(last).collect();
        if lines.iter().all(|line| line.is_fixed) {
            return self.shifted(shift);
        }
        for line in lines.iter_mut().filter(|line| line.is_fixed) {
            line.at = shift.position(line.at)?;
        }
        Some(new)
    }

    pub fn write(&self) -> String {
        let mut text = String::new();
        if let Some(sheet) = &self.sheet {
            text.push_str(&quoted(sheet));
            text.push('!');
        }
        text.push_str(&self.first.write());
        if let Some(last) = &self.last {
            text.push(':');
            text.push_str(&last.write());
        }
        text
    }
}

/// How the cells of a rule move.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub axis: Axis,
    /// The first and the last row or column, with its new place.
    pub ends: [(u32, Option<u32>); 2],
    /// The first one of the rule afterwards.
    pub first: u32,
}

impl Rule {
    /// The new text for the row or column `at`, which is written for the first cell of the rule.
    ///
    /// All cells of a rule have the same distance to what they look at, but a change can be right between some
    /// of them and that. So the distance stays when it is still right at one end of the rule.
    fn line(&self, at: u32, position: impl Fn(u32) -> Option<u32>) -> Option<u32> {
        let old = i64::from(at) - i64::from(self.ends[0].0);
        let distance = |(end, new): (u32, Option<u32>)| {
            let target = u32::try_from(i64::from(end) + old).ok()?;
            Some(i64::from(position(target)?) - i64::from(new?))
        };
        let new: Vec<i64> = self.ends.into_iter().filter_map(distance).collect();
        let distance = if new.contains(&old) { old } else { *new.first()? };
        let length = i64::from(self.axis.length());
        Some((i64::from(self.first) + distance).rem_euclid(length) as u32)
    }
}

impl Corner {
    fn line(&mut self, axis: Axis) -> Option<&mut Line> {
        match axis {
            Axis::Rows => self.row.as_mut(),
            Axis::Columns => self.column.as_mut(),
        }
    }

    fn write(&self) -> String {
        let sign = |line: &Line| if line.is_fixed { "$" } else { "" };
        let column = self.column.map(|line| format!("{}{}", sign(&line), column_name(line.at)));
        let row = self.row.map(|line| format!("{}{}", sign(&line), line.at + 1));
        column.unwrap_or_default() + &row.unwrap_or_default()
    }

    /// Reads `$B3`, `B` or `$3`.
    pub fn parse(word: &str) -> Option<Self> {
        let (rest, is_fixed) = strip_sign(word);
        let letters = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let (letters, rest) = rest.split_at(letters);
        if letters.is_empty() {
            return Some(Self { row: Some(Line { at: parse_row(rest)?, is_fixed }), column: None });
        }
        let column = Some(Line { at: parse_column(letters)?, is_fixed });
        if rest.is_empty() {
            return Some(Self { row: None, column });
        }
        let (rest, is_fixed) = strip_sign(rest);
        Some(Self { row: Some(Line { at: parse_row(rest)?, is_fixed }), column })
    }

    pub fn is_cell(&self) -> bool {
        self.row.is_some() && self.column.is_some()
    }
}

fn strip_sign(word: &str) -> (&str, bool) {
    word.strip_prefix('$').map_or((word, false), |rest| (rest, true))
}

/// Excel doesn't tell large letters from small ones.
pub fn same_sheet(one: &str, other: &str) -> bool {
    one == other || one.to_lowercase() == other.to_lowercase()
}

/// The name of a sheet as a formula has it.
pub fn quoted(sheet: &str) -> String {
    let is_plain = sheet.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !sheet.starts_with(|c: char| c.is_numeric())
        // `A1` and `R1C1` would be cells.
        && !(sheet.is_ascii() && sheet.ends_with(|c: char| c.is_ascii_digit()) && sheet.len() < 12
            && Corner::parse(sheet).is_some() || looks_like_r1c1(sheet));
    if is_plain { sheet.into() } else { format!("'{}'", sheet.replace('\'', "''")) }
}

fn looks_like_r1c1(sheet: &str) -> bool {
    let rest = sheet.trim_start_matches(['r', 'R', 'c', 'C']);
    rest.len() < sheet.len() && rest.chars().all(|c| c.is_ascii_digit() || matches!(c, 'c' | 'C'))
}

//! Cells, areas, and where they go when rows or columns come and go.

use std::fmt::{self, Display};

pub const ROWS: u32 = 1_048_576;
pub const COLUMNS: u32 = 16_384;

/// A cell. Both count from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Place {
    pub row: u32,
    pub column: u32,
}

/// A rectangle of cells, with its first and its last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Area {
    pub first: Place,
    pub last: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Rows,
    Columns,
}

/// `count` rows or columns come before `at`, or go from there on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    pub axis: Axis,
    pub at: u32,
    pub count: u32,
    pub removes: bool,
}

impl Place {
    pub fn new(row: u32, column: u32) -> Self {
        Self { row, column }
    }

    /// Reads `B3`.
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.find(|c: char| c.is_ascii_digit())?;
        let (letters, digits) = text.split_at(digits);
        Some(Self { row: parse_row(digits)?, column: parse_column(letters)? })
    }

    pub fn along(&self, axis: Axis) -> u32 {
        match axis {
            Axis::Rows => self.row,
            Axis::Columns => self.column,
        }
    }
}

impl Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}{}", column_name(self.column), self.row + 1)
    }
}

impl Area {
    pub fn new(first: Place, last: Place) -> Self {
        Self {
            first: Place::new(first.row.min(last.row), first.column.min(last.column)),
            last: Place::new(first.row.max(last.row), first.column.max(last.column)),
        }
    }

    /// Reads `B3:C5`, or `B3` for one cell.
    pub fn parse(text: &str) -> Option<Self> {
        let (first, last) = text.split_once(':').unwrap_or((text, text));
        Some(Self::new(Place::parse(first)?, Place::parse(last)?))
    }

    pub fn has(&self, place: Place) -> bool {
        (self.first.row..=self.last.row).contains(&place.row)
            && (self.first.column..=self.last.column).contains(&place.column)
    }

    pub fn touches(&self, other: &Area) -> bool {
        self.first.row <= other.last.row
            && other.first.row <= self.last.row
            && self.first.column <= other.last.column
            && other.first.column <= self.last.column
    }

    pub fn count(&self) -> u64 {
        u64::from(self.last.row - self.first.row + 1)
            * u64::from(self.last.column - self.first.column + 1)
    }

    /// All its cells, row by row.
    pub fn places(self) -> impl Iterator<Item = Place> {
        (self.first.row..=self.last.row).flat_map(move |row| {
            (self.first.column..=self.last.column).map(move |column| Place::new(row, column))
        })
    }

    /// Such as `$B$3:$C$5`, which is the same in every cell.
    pub fn fixed(&self) -> String {
        let place = |at: Place| format!("${}${}", column_name(at.column), at.row + 1);
        format!("{}:{}", place(self.first), place(self.last))
    }

    pub fn is_in_the_sheet(&self) -> bool {
        self.last.row < ROWS && self.last.column < COLUMNS
    }
}

impl Display for Area {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.first == self.last {
            return self.first.fmt(f);
        }
        write!(f, "{}:{}", self.first, self.last)
    }
}

impl Axis {
    /// How many there can be.
    pub fn length(self) -> u32 {
        match self {
            Axis::Rows => ROWS,
            Axis::Columns => COLUMNS,
        }
    }
}

impl Shift {
    /// Where a row or column goes. `None` when it goes away, or off the end of the sheet.
    pub fn position(&self, old: u32) -> Option<u32> {
        if old < self.at {
            return Some(old);
        }
        if self.removes {
            return (old - self.at >= self.count).then(|| old - self.count);
        }
        old.checked_add(self.count).filter(|new| *new < self.axis.length())
    }

    /// Where the rows or columns from `first` to `last` go. What comes in between belongs to them.
    pub fn span(&self, first: u32, last: u32) -> Option<(u32, u32)> {
        if !self.removes {
            let end = self.position(last).unwrap_or(self.axis.length() - 1);
            return Some((self.position(first)?, end));
        }
        // The first one that stays, and the last one that stays.
        let start = self.position(first).unwrap_or(self.at);
        let end = match self.position(last) {
            Some(end) => end,
            None => self.at.checked_sub(1)?,
        };
        (start <= end).then_some((start, end))
    }

    pub fn place(&self, old: Place) -> Option<Place> {
        let new = self.position(old.along(self.axis))?;
        Some(match self.axis {
            Axis::Rows => Place::new(new, old.column),
            Axis::Columns => Place::new(old.row, new),
        })
    }

    pub fn area(&self, old: Area) -> Option<Area> {
        let (first, last) = self.span(old.first.along(self.axis), old.last.along(self.axis))?;
        Some(match self.axis {
            Axis::Rows => Area {
                first: Place::new(first, old.first.column),
                last: Place::new(last, old.last.column),
            },
            Axis::Columns => Area {
                first: Place::new(old.first.row, first),
                last: Place::new(old.last.row, last),
            },
        })
    }

    /// Whether `area` gets another size, or loses all of it.
    pub fn cuts(&self, area: Area) -> bool {
        self.area(area).is_none_or(|new| new.count() != area.count())
    }
}

/// Reads the `3` of `B3`.
pub fn parse_row(text: &str) -> Option<u32> {
    if text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok().filter(|row| (1..=ROWS).contains(row)).map(|row: u32| row - 1)
}

/// Reads the `B` of `B3`.
pub fn parse_column(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let digit = |letter: u8| u32::from(letter.to_ascii_uppercase() - b'A') + 1;
    let number = text.bytes().fold(0, |sum, letter| sum * 26 + digit(letter));
    (number <= COLUMNS).then(|| number - 1)
}

pub fn column_name(column: u32) -> String {
    let mut name = Vec::new();
    let mut rest = column + 1;
    while rest > 0 {
        name.insert(0, char::from(b'A' + ((rest - 1) % 26) as u8));
        rest = (rest - 1) / 26;
    }
    name.into_iter().collect()
}

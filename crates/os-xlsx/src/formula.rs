//! Finds the references in a formula and changes only them. The rest of the formula stays as it is written,
//! also what nobody here understands.

use crate::place::{COLUMNS, Place, ROWS};
use crate::reference::{Corner, Line, Reference};

/// A place that a formula names.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    Reference(Reference),
    /// On several sheets, such as `Jan:Dec!B2`.
    ManySheets,
    /// A word that isn't a function, or a part of a table. It can stand for any cells. Some names are only for
    /// one sheet.
    Name(Option<String>, String),
    Function(String),
}

/// What a formula gets instead of a reference that has lost all its cells.
pub const LOST: &str = "#REF!";

/// Calls `change` for everything found in `formula`. It gives the new text for it, or nothing to leave it.
pub fn rewrite(formula: &str, change: &mut dyn FnMut(&Found) -> Option<String>) -> String {
    let mut out = String::with_capacity(formula.len());
    for (raw, found) in words(formula) {
        match found.and_then(|found| change(&found)) {
            Some(new) => out.push_str(&new),
            None => out.push_str(raw),
        }
    }
    out
}

/// The formula in pieces, each with what it names. Together they are the whole text.
pub fn words(formula: &str) -> Vec<(&str, Option<Found>)> {
    let mut reader = Reader { formula, at: 0 };
    let mut words = Vec::new();
    while reader.at < formula.len() {
        let start = reader.at;
        let found = reader.next();
        words.push((&formula[start..reader.at], found));
    }
    words
}

/// Everything that a formula names.
pub fn found_in(formula: &str) -> Vec<Found> {
    words(formula).into_iter().filter_map(|(_, found)| found).collect()
}

/// The formula as it is in a cell that is `rows` and `columns` further. `None` when it isn't possible.
pub fn translate(formula: &str, from: Place, to: Place) -> String {
    let go = |line: Option<Line>, from: u32, to: u32, length: u32| match line {
        Some(Line { at, is_fixed: false }) => {
            // Excel goes on at the other end of the sheet.
            let at = (i64::from(at) + i64::from(to) - i64::from(from)).rem_euclid(length.into());
            Some(Line { at: at as u32, is_fixed: false })
        }
        fixed => fixed,
    };
    let corner = |corner: Corner| Corner {
        row: go(corner.row, from.row, to.row, ROWS),
        column: go(corner.column, from.column, to.column, COLUMNS),
    };
    rewrite(formula, &mut |found| match found {
        Found::Reference(old) => Some(
            Reference {
                sheet: old.sheet.clone(),
                first: corner(old.first),
                last: old.last.map(corner),
            }
            .write(),
        ),
        _ => None,
    })
}

/// Goes through a formula, one word at a time.
struct Reader<'a> {
    formula: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.formula[self.at..]
    }

    fn next(&mut self) -> Option<Found> {
        let first = self.rest().chars().next()?;
        match first {
            '"' => self.skip_quotes('"'),
            '\'' => {
                let start = self.at + 1;
                self.skip_quotes('\'');
                let name = self.formula[start..self.at].strip_suffix('\'').unwrap_or_default();
                return self.behind_sheet(name.replace("''", "'"));
            }
            '[' => {
                // Another file, such as `[1]Sales!A1`. Alone, it is a part of the table around the formula.
                let start = self.at;
                match self.rest().find(']') {
                    Some(end) if !self.rest()[1..].starts_with(['[', '@', '#']) => {
                        self.at += end + 1;
                    }
                    _ => self.skip_brackets(),
                }
                self.word();
                if self.eat("!") {
                    self.reference();
                    return None;
                }
                return Some(Found::Name(None, self.formula[start..self.at].into()));
            }
            '#' => {
                // An error such as `#REF!`, or the sign behind a cell that fills others.
                let is_end = |c: char| !(c.is_ascii_uppercase() || matches!(c, '/' | '0'));
                self.at += 1;
                let end = self.rest().find(is_end).unwrap_or(self.rest().len());
                self.at += end;
                if end > 0 && self.rest().starts_with(['!', '?']) {
                    self.at += 1;
                }
            }
            _ if is_letter(first) => return self.words(),
            _ if first.is_ascii_digit() || first == '.' => return self.number(),
            _ => self.at += first.len_utf8(),
        }
        None
    }

    /// A function, a name, or a reference.
    fn words(&mut self) -> Option<Found> {
        let start = self.at;
        if let Some(reference) = self.reference() {
            // `A1` can also be the start of `A1:Z1!B2`, or of `LOG10(`.
            if !self.rest().starts_with(['!', '(', '[']) {
                return Some(Found::Reference(Reference { sheet: None, ..reference }));
            }
            self.at = start;
        }
        let word = self.word();
        if self.eat("!") {
            self.at -= 1;
            return self.behind_sheet(word);
        }
        if self.rest().starts_with('(') {
            return Some(Found::Function(word));
        }
        if self.rest().starts_with('[') {
            self.skip_brackets();
            return Some(Found::Name(None, self.formula[start..self.at].into()));
        }
        if self.rest().starts_with(':') {
            let end = self.at;
            self.at += 1;
            if !self.word().is_empty() && self.eat("!") {
                self.reference();
                return Some(Found::ManySheets);
            }
            self.at = end;
        }
        let is_constant = matches!(word.to_ascii_uppercase().as_str(), "TRUE" | "FALSE");
        (!is_constant).then_some(Found::Name(None, word))
    }

    /// What comes behind the name of a sheet.
    fn behind_sheet(&mut self, sheet: String) -> Option<Found> {
        if !self.eat("!") {
            return None;
        }
        let is_other_file = sheet.contains('[');
        // A name can't have a colon, so these are two.
        let are_many = sheet.contains(':');
        let start = self.at;
        let reference = self.reference().filter(|_| !self.rest().starts_with('('));
        match reference {
            _ if is_other_file => None,
            _ if are_many => Some(Found::ManySheets),
            Some(reference) => {
                Some(Found::Reference(Reference { sheet: Some(sheet), ..reference }))
            }
            None => {
                // `Sheet1!#REF!` or a name that is only for this sheet.
                self.at = start;
                let word = if self.eat(LOST) { LOST.into() } else { self.word() };
                (!word.is_empty()).then_some(Found::Name(Some(sheet), word))
            }
        }
    }

    /// Reads a cell, an area, columns or rows. Without one, nothing is read.
    fn reference(&mut self) -> Option<Reference> {
        let start = self.at;
        let reference = self.read_reference();
        if reference.is_none() {
            self.at = start;
        }
        reference
    }

    fn read_reference(&mut self) -> Option<Reference> {
        let first = Corner::parse(&self.word())?;
        let end = self.at;
        if self.eat(":")
            && let Some(last) = Corner::parse(&self.word())
            && first.row.is_some() == last.row.is_some()
            && first.column.is_some() == last.column.is_some()
            && !self.rest().starts_with(['!', '(', '['])
        {
            return Some(Reference { sheet: None, first, last: Some(last) });
        }
        self.at = end;
        first.is_cell().then_some(Reference { sheet: None, first, last: None })
    }

    /// A number, or rows such as `4:4`.
    fn number(&mut self) -> Option<Found> {
        if let Some(rows) = self.reference() {
            return Some(Found::Reference(rows));
        }
        let mut before = ' ';
        while let Some(c) = self.rest().chars().next() {
            let is_sign = matches!(c, '+' | '-') && matches!(before, 'E' | 'e');
            if !(c.is_ascii_digit() || matches!(c, '.' | 'E' | 'e') || is_sign) {
                break;
            }
            before = c;
            self.at += 1;
        }
        // Something like `1abc` isn't a number, and must not end up as `abc`.
        self.word();
        None
    }

    fn word(&mut self) -> String {
        let rest = self.rest();
        let is_end = |c: char| !(is_letter(c) || c.is_numeric() || matches!(c, '.' | '?'));
        let word = rest[..rest.find(is_end).unwrap_or(rest.len())].to_string();
        self.at += word.len();
        word
    }

    fn eat(&mut self, text: &str) -> bool {
        let is_next = self.rest().starts_with(text);
        if is_next {
            self.at += text.len();
        }
        is_next
    }

    /// Two quotes in a row stand for one, which works by itself: the next text begins there.
    fn skip_quotes(&mut self, quote: char) {
        self.at += 1;
        loop {
            match self.rest().find(quote) {
                Some(end) => self.at += end + 1,
                None => {
                    self.at = self.formula.len();
                    return;
                }
            }
            if !self.rest().starts_with(quote) {
                return;
            }
            self.at += 1;
        }
    }

    /// In the name of a column, `'` stands before a bracket that is a letter of it.
    fn skip_brackets(&mut self) {
        let mut depth = 0;
        let mut is_letter = false;
        for (at, c) in self.rest().char_indices() {
            match c {
                _ if is_letter => is_letter = false,
                '\'' => is_letter = true,
                '[' => depth += 1,
                ']' if depth == 1 => {
                    self.at += at + 1;
                    return;
                }
                ']' => depth -= 1,
                _ => {}
            }
        }
        self.at = self.formula.len();
    }
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic() || matches!(c, '_' | '$' | '\\')
}

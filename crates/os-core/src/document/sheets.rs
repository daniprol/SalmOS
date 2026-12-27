//! The sheets of a book, such as an Excel file. A book is one document: a line for each name that formulas use, and
//! then for each sheet its title and its rows. A CSV file is like the rows of one sheet that has no title.

use std::ops::Range;

use super::cells::{CELL, separator_of};
use super::{Line, LineKind};

/// Where a sheet is in the lines of its document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    /// The line with its name, and with what is special about its columns.
    pub title: Option<usize>,
    pub rows: Range<usize>,
}

impl Sheet {
    pub fn name<'l>(&self, lines: &'l [Line]) -> &'l str {
        self.title.and_then(|title| lines.get(title)).map_or("", |title| &title.text)
    }
}

/// All sheets, at least one.
pub fn sheets_of(lines: &[Line]) -> Vec<Sheet> {
    if !is_book(lines) {
        return vec![Sheet { title: None, rows: 0..lines.len() }];
    }
    let mut sheets: Vec<Sheet> = Vec::new();
    for (at, _) in lines.iter().enumerate().filter(|(_, line)| line.kind == LineKind::Sheet) {
        if let Some(last) = sheets.last_mut() {
            last.rows.end = at;
        }
        sheets.push(Sheet { title: Some(at), rows: at + 1..lines.len() });
    }
    sheets
}

/// The sheet with this name, in capital or small letters. Without a name it is the first one.
pub fn sheet_named(lines: &[Line], name: Option<&str>) -> Option<Sheet> {
    let mut sheets = sheets_of(lines).into_iter();
    match name.filter(|name| !name.is_empty()) {
        Some(name) => sheets.find(|sheet| sheet.name(lines).to_lowercase() == name.to_lowercase()),
        None => sheets.next(),
    }
}

/// Whether the document has sheets with names.
pub fn is_book(lines: &[Line]) -> bool {
    lines.first().is_some_and(|line| matches!(line.kind, LineKind::Sheet | LineKind::Name))
}

/// The sign between the cells of all rows.
pub fn separator_in(lines: &[Line]) -> char {
    match lines.first() {
        Some(line) if line.kind != LineKind::Plain => CELL,
        Some(line) => separator_of(&line.text),
        None => ',',
    }
}

/// Takes `Prices!B2` apart into the name of the sheet and that of the cells. A name with spaces has signs around it, as
/// in `'My prices'!B2`.
pub fn split_sheet(name: &str) -> (Option<String>, &str) {
    let Some((sheet, cells)) = name.trim().rsplit_once('!') else { return (None, name) };
    let quoted = sheet.strip_prefix('\'').and_then(|sheet| sheet.strip_suffix('\''));
    (Some(quoted.map_or_else(|| sheet.into(), |sheet| sheet.replace("''", "'"))), cells)
}

#[cfg(test)]
mod tests {
    use super::super::lines_of;
    use super::*;

    #[test]
    fn a_book_has_its_sheets_one_after_the_other() {
        let line = |kind, text: &str| Line { kind, ..Line::from(text) };
        let lines = [
            line(LineKind::Name, "Rate"),
            line(LineKind::Sheet, "Prices"),
            line(LineKind::Row, "1"),
            line(LineKind::Row, "2"),
            line(LineKind::Sheet, "Total"),
            line(LineKind::Row, ""),
        ];
        let sheets = sheets_of(&lines);
        assert_eq!(sheets[0], Sheet { title: Some(1), rows: 2..4 });
        assert_eq!(sheets[1], Sheet { title: Some(4), rows: 5..6 });
        assert_eq!(sheet_named(&lines, Some("TOTAL")).as_ref(), sheets.get(1));
        assert_eq!(sheet_named(&lines, None).as_ref(), sheets.first());
        assert_eq!(sheet_named(&lines, Some("Other")), None);
        assert_eq!(separator_in(&lines), CELL);
    }

    #[test]
    fn a_csv_file_is_one_sheet() {
        let lines = lines_of("a;b\n1;2");
        assert_eq!(sheets_of(&lines), [Sheet { title: None, rows: 0..2 }]);
        assert_eq!(separator_in(&lines), ';');
        assert_eq!(sheets_of(&[]), [Sheet { title: None, rows: 0..0 }]);
    }

    #[test]
    fn cells_can_have_the_name_of_their_sheet_before_them() {
        assert_eq!(split_sheet("B2:C5"), (None, "B2:C5"));
        assert_eq!(split_sheet("Prices!B2"), (Some("Prices".into()), "B2"));
        assert_eq!(split_sheet("'Dani''s list'!3:4"), (Some("Dani's list".into()), "3:4"));
    }
}

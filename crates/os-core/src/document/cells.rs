//! The lines of a CSV file as the cells of a table.
//!
//! The file stays the truth. A cell that changes is written into its line, and everything else in the line
//! stays as it was. In a table, the `letter` of a [`Spot`](super::Spot) is the column.
//!
//! The rows of a book, such as an Excel file, are lines too. They have a separator that no text has, so nothing there
//! needs quotes, and each row is one line.

use std::ops::Range;

use super::Line;

/// Between the cells of a [`Row`](super::LineKind::Row).
pub const CELL: char = '\u{1f}';
/// A line break in one of them.
pub const BREAK: char = '\u{2028}';
/// Between two paragraphs in a cell, for tables in the text of a document.
pub const PARAGRAPH: char = '\u{2029}';
const QUOTE: char = '"';
/// A text in quotes can have several lines. After so many, the quote was only a sign that nobody closed.
const MOST_IN_ROW: usize = 100;

/// The sign between the cells: the one of these that the first line has most often.
pub fn separator_of(first_line: &str) -> char {
    let count = |sign: char| places(first_line, sign).0.len();
    let mut best = ',';
    for sign in [';', '\t'] {
        if count(sign) > count(best) {
            best = sign;
        }
    }
    best
}

/// What the cells say, without the quotes that the file needs.
pub fn cells_of(row: &str, separator: char) -> Vec<String> {
    places(row, separator).0.into_iter().map(|place| plain(&row[place], separator)).collect()
}

/// The lines of each row. Most rows have one. The first line has to begin a row.
pub fn rows_of(lines: &[Line], separator: char) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let end = at + lines_in_row(&lines[at..], separator);
        rows.push(at..end);
        at = end;
    }
    rows
}

/// The first line of the row that a line is in, and the number of this row, from 0.
pub fn start_of_row(lines: &[Line], separator: char, line: usize) -> (usize, usize) {
    let (mut start, mut row) = (0, 0);
    while start < lines.len() {
        let end = start + lines_in_row(&lines[start..], separator);
        if end > line {
            break;
        }
        (start, row) = (end, row + 1);
    }
    (start, row)
}

/// The row with another text in one cell. A row that is too short gets empty cells up to there.
pub fn with_cell(row: &str, separator: char, column: usize, text: &str) -> String {
    let (places, _) = places(row, separator);
    let written = quoted(text, separator);
    match places.get(column) {
        // The same words can be written in several ways, and this one is the person's.
        Some(place) if plain(&row[place.clone()], separator) == text => row.into(),
        Some(place) => format!("{}{written}{}", &row[..place.start], &row[place.end..]),
        None => {
            let missing = separator.to_string().repeat(column + 1 - places.len());
            format!("{row}{missing}{written}")
        }
    }
}

/// The row with empty cells before one of its cells. A shorter row stays as it is.
pub fn with_new_cells(row: &str, separator: char, column: usize, count: usize) -> String {
    match places(row, separator).0.get(column) {
        Some(place) => {
            let (before, after) = row.split_at(place.start);
            format!("{before}{}{after}", separator.to_string().repeat(count))
        }
        None => row.into(),
    }
}

/// The row without some of its cells.
pub fn without_cells(row: &str, separator: char, columns: Range<usize>) -> String {
    let (places, _) = places(row, separator);
    let kept = (0..).zip(&places).filter(|(column, _)| !columns.contains(column));
    let kept: Vec<&str> = kept.map(|(_, place)| &row[place.clone()]).collect();
    kept.join(&separator.to_string())
}

/// The text as a cell of a file, in quotes when it needs them.
pub(super) fn quoted(text: &str, separator: char) -> String {
    if separator == CELL {
        return text.replace("\r\n", "\n").replace(['\n', '\r'], "\u{2028}").replace(CELL, " ");
    }
    let needs_quotes = text.contains([separator, QUOTE, '\n', '\r']);
    if needs_quotes { format!("\"{}\"", text.replace('"', "\"\"")) } else { text.into() }
}

fn plain(written: &str, separator: char) -> String {
    if separator == CELL {
        return written.replace(BREAK, "\n");
    }
    let inner = written.strip_prefix(QUOTE).and_then(|rest| rest.strip_suffix(QUOTE));
    inner.map_or_else(|| written.into(), |inner| inner.replace("\"\"", "\""))
}

fn lines_in_row(lines: &[Line], separator: char) -> usize {
    // Nearly all lines end here, and a file can have a hundred thousand of them.
    if separator == CELL || !lines[0].text.contains(QUOTE) {
        return 1;
    }
    let mut row = String::new();
    for (index, line) in lines.iter().take(MOST_IN_ROW).enumerate() {
        if index > 0 {
            row.push('\n');
        }
        row.push_str(&line.text);
        let may_end = index == 0 || line.text.contains(QUOTE);
        if may_end && !places(&row, separator).1 {
            return index + 1;
        }
    }
    1
}

/// Where each cell is, with its quotes, and whether the last one is still open. There is always one.
fn places(row: &str, separator: char) -> (Vec<Range<usize>>, bool) {
    let mut places = Vec::new();
    let (mut start, mut is_open) = (0, false);
    for (at, letter) in row.char_indices() {
        if separator == CELL {
            if letter == CELL {
                places.push(start..at);
                start = at + letter.len_utf8();
            }
        } else if letter == QUOTE && (is_open || at == start) {
            // Two quotes in a cell close it and open it again.
            is_open = !is_open;
        } else if letter == QUOTE && row[..at].ends_with(QUOTE) && row[start..].starts_with(QUOTE) {
            is_open = true;
        } else if letter == separator && !is_open {
            places.push(start..at);
            start = at + letter.len_utf8();
        }
    }
    places.push(start..row.len());
    (places, is_open)
}

#[cfg(test)]
mod tests {
    use super::super::lines_of;
    use super::*;

    #[test]
    fn cells_are_read_without_their_quotes() {
        assert_eq!(
            cells_of(r#"a,"b, c","say ""hi""",,5"#, ','),
            ["a", "b, c", "say \"hi\"", "", "5"]
        );
        assert_eq!(cells_of("", ','), [""]);
        assert_eq!(cells_of("niño;1,5", ';'), ["niño", "1,5"]);
        assert_eq!(cells_of(r#"5" pipe,6" pipe"#, ','), ["5\" pipe", "6\" pipe"]);
    }

    #[test]
    fn the_separator_is_the_one_that_the_first_line_uses() {
        assert_eq!(separator_of("name,age"), ',');
        assert_eq!(separator_of("name;age;1,5"), ';');
        assert_eq!(separator_of("name\tage"), '\t');
        assert_eq!(separator_of(r#""a;b;c",d"#), ',', "signs in quotes don't count");
        assert_eq!(separator_of("one"), ',');
    }

    #[test]
    fn only_the_changed_cell_is_written_again() {
        let row = r#" a ,"b",007,"#;
        assert_eq!(with_cell(row, ',', 2, "8"), r#" a ,"b",8,"#);
        assert_eq!(with_cell(row, ',', 1, "x, y"), r#" a ,"x, y",007,"#);
        assert_eq!(with_cell("a", ',', 3, "d"), "a,,,d");
    }

    #[test]
    fn cells_come_and_go() {
        assert_eq!(with_new_cells(r#"a,"b,c",d"#, ',', 1, 2), r#"a,,,"b,c",d"#);
        assert_eq!(with_new_cells("a", ',', 1, 2), "a");
        assert_eq!(without_cells(r#"a,"b,c",d"#, ',', 1..2), "a,d");
        assert_eq!(without_cells("a", ',', 0..5), "");
    }

    #[test]
    fn whatever_is_written_is_read_again() {
        for text in ["", "a", "a,b", "say \"hi\"", "\"", "two\nlines", "a;b\tc", " space ", "\"\""]
        {
            for separator in [',', ';', '\t', CELL] {
                let row = with_cell("1,2;3\t4", separator, 1, text);
                assert_eq!(cells_of(&row, separator)[1], text, "{row}");
            }
        }
    }

    #[test]
    fn a_text_in_quotes_can_have_several_lines() {
        let lines = lines_of("a,\"two\nlines, and\n\"\"more\"\"\",c\nd\n5\" x\n\"open");
        assert_eq!(rows_of(&lines, ','), [0..3, 3..4, 4..5, 5..6]);
        assert_eq!(
            [0, 2, 3, 5].map(|line| start_of_row(&lines, ',', line)),
            [(0, 0), (0, 0), (3, 1), (5, 3)]
        );
    }
}

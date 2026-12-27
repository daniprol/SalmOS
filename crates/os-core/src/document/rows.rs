//! Typing where a page has tables. A row is one line, and nothing that somebody types or deletes in its cells
//! changes how many cells it has.

use super::cells::{CELL, PARAGRAPH, cells_of, rows_of};
use super::typing::put as put_in_text;
use super::{Line, LineKind, Selection, Spot, Step, lines_of};

/// More cells than this beside each other are no table for a page.
const MOST_COLUMNS: usize = 60;

/// Like [`super::put`], for lines of which the first or the last one is a row. The cells between both ends become
/// empty, and other lines there go away.
pub(super) fn put(old: &[Line], selection: Selection, text: &str) -> Option<(Step, Spot)> {
    let (from, to) = selection.ends();
    let (first, last) = (old.first()?, old.last()?);
    let is_one = old.len() == 1;
    let end = if is_one { to.letter } else { first.letters() };
    let (mut new, caret) = if first.kind == LineKind::Row {
        let (row, letter) = first.with_in_cell(from.letter, end, text);
        (vec![row], Spot { letter, ..from })
    } else {
        let rest = Selection { from, to: Spot { letter: end, ..from } };
        let (Step::Lines { new, .. }, caret) =
            put_in_text(std::slice::from_ref(first), from.line, rest, text)?;
        (new, caret)
    };
    if !is_one {
        let rows = old[1..old.len() - 1].iter().filter(|line| line.kind == LineKind::Row);
        new.extend(rows.map(|row| row.with_in_cell(0, row.letters(), "").0));
        new.push(match last.kind {
            LineKind::Row => last.with_in_cell(0, to.letter, "").0,
            _ => Line { origin: last.origin, ..last.split_at(to.letter).1 },
        });
    }
    Some((Step::Lines { at: from.line, old: old.to_vec(), new }, caret))
}

/// The table that a copied text is: lines with tabs between their cells, as spreadsheets copy them. `None` when it is
/// no table.
pub fn table_in(text: &str) -> Option<Vec<Line>> {
    let lines = lines_of(text.strip_suffix('\n').unwrap_or(text));
    let rows = rows_of(&lines, '\t').into_iter().map(|row| {
        let row = lines[row].iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
        cells_of(&row, '\t')
    });
    let rows: Vec<Vec<String>> = rows.collect();
    let columns = rows.first()?.len();
    let is_table = rows.len() > 1
        && (2..=MOST_COLUMNS).contains(&columns)
        && rows.iter().all(|row| row.len() == columns);
    let line = |row: Vec<String>| {
        let cells = row.iter().map(|cell| cell.replace('\n', &PARAGRAPH.to_string()));
        let text = cells.collect::<Vec<_>>().join(&CELL.to_string());
        Line { kind: LineKind::Row, ..Line::from(&*text) }
    };
    is_table.then(|| rows.into_iter().map(line).collect())
}

impl Line {
    /// This row with a text in the place of some letters, and where the text ends.
    fn with_in_cell(&self, from: usize, to: usize, text: &str) -> (Line, usize) {
        let (mut row, _) = self.split_at(from);
        let gone = self.text.chars().take(to).skip(from).filter(|letter| *letter == CELL);
        let gone: String = gone.collect();
        if from == to {
            row.marks.extend(self.waiting_at(from));
        }
        row.write(&text.replace('\n', &PARAGRAPH.to_string()));
        let end = row.letters();
        row.text.push_str(&gone);
        row.append(self.split_at(to).1);
        (Line { cells: self.cells.clone(), origin: self.origin, ..row }, end)
    }

    /// The first and the last letter of the cell of a row around a place.
    pub fn cell_at(&self, letter: usize) -> (usize, usize) {
        let signs = self.text.chars().enumerate().filter(|(_, it)| *it == CELL).map(|(at, _)| at);
        let (mut start, mut end) = (0, self.letters());
        for at in signs {
            if at < letter {
                start = at + 1;
            } else {
                end = at;
                break;
            }
        }
        (start, end)
    }

    /// A row like this one with nothing in it.
    pub fn empty_row(&self) -> Line {
        let row = self.with_in_cell(0, self.letters(), "").0;
        Line { origin: None, marks: Vec::new(), ..row }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Mark, MarkLook, put, text_of};
    use super::*;

    fn row(text: &str) -> Line {
        Line { kind: LineKind::Row, ..Line::from(&*text.replace('|', "\u{1f}")) }
    }

    fn after(lines: &[Line], from: (usize, usize), to: (usize, usize), text: &str) -> String {
        let spot = |(line, letter)| Spot { line, letter };
        let selection = Selection { from: spot(from), to: spot(to) };
        let (step, caret) = put(lines, 0, selection, text).unwrap();
        let mut lines = lines.to_vec();
        step.apply(&mut lines).unwrap();
        let text = text_of(&lines).replace(CELL, "|").replace(PARAGRAPH, "¶");
        format!("{text} {}:{}", caret.line, caret.letter)
    }

    #[test]
    fn a_row_keeps_its_cells() {
        let lines = ["text".into(), row("ab|cd"), row("e|f"), "end".into()];
        assert_eq!(after(&lines, (1, 1), (1, 1), "x"), "text\naxb|cd\ne|f\nend 1:2");
        assert_eq!(after(&lines, (1, 1), (1, 1), "\n"), "text\na¶b|cd\ne|f\nend 1:2");
        assert_eq!(after(&lines, (1, 1), (1, 4), "x"), "text\nax|d\ne|f\nend 1:2");
        assert_eq!(after(&lines, (1, 1), (2, 2), ""), "text\na|\n|f\nend 1:1");
        assert_eq!(after(&lines, (0, 2), (1, 1), "y"), "tey\nb|cd\ne|f\nend 0:3");
        assert_eq!(after(&lines, (2, 1), (3, 1), ""), "text\nab|cd\ne|\nnd 2:1");
        assert_eq!(after(&lines, (0, 2), (3, 1), ""), "tend 0:2");
        assert_eq!(after(&lines, (2, 3), (3, 0), ""), "text\nab|cd\ne|f\nend 2:3", "no change");
    }

    #[test]
    fn letters_in_cells_keep_their_looks() {
        let bold = |from, to| Mark { from, to, look: MarkLook::Bold };
        let line = Line { marks: vec![bold(0, 2), bold(3, 5)], origin: Some(7), ..row("ab|cd") };
        let (new, _) = line.with_in_cell(1, 1, "x");
        assert_eq!((new.marks, new.origin), (vec![bold(0, 3), bold(4, 6)], Some(7)));
        assert_eq!(line.with_in_cell(3, 3, "x").0.marks, [bold(0, 2), bold(4, 6)]);
        assert_eq!((line.cell_at(2), line.cell_at(3)), ((0, 2), (3, 5)));
    }

    #[test]
    fn copied_cells_are_a_table() {
        let texts = |text| table_in(text).map(|rows| text_of(&rows).replace(CELL, "|"));
        assert_eq!(texts("a\tb\nc\t\n").as_deref(), Some("a|b\nc|"));
        assert_eq!(texts("a\t\"b\nc\"\nd\te").as_deref(), Some("a|b\u{2029}c\nd|e"));
        assert_eq!((texts("fn a() {\n\tb\n}"), texts("a\tb"), texts("a\nb")), (None, None, None));
    }
}

//! Letters at places become lines of text. What stands in one column on the page stands in one column of the text too, so that
//! a table is still a table.

use std::collections::BTreeMap;

use hayro::kurbo::{Affine, Point};

/// A letter, or a few that are drawn as one, such as `fi`.
#[derive(Debug, Clone, PartialEq)]
pub struct Letter {
    pub text: String,
    /// Where it stands on its line. Down is more.
    pub start: Point,
    /// Where the next one goes.
    pub end: Point,
    /// How high its font is.
    pub size: f64,
}

/// A space, as a part of the size of the letters.
const GAP: f64 = 0.18;
/// Too much for a space: here another column begins.
const COLUMN_GAP: f64 = 1.2;
/// Of a line, so that a strange page is no endless text.
const MAX_COLUMN: usize = 200;

/// The letters as lines, from the top. What goes in another direction comes after it, such as the edge of a drawing. A page can
/// also be all turned, such as one with a wide table.
pub fn lines_of(letters: Vec<Letter>) -> String {
    let mut directions: BTreeMap<(i64, i64), Vec<Letter>> = BTreeMap::new();
    let mut degrees = 0;
    for letter in letters {
        let along = letter.end - letter.start;
        // An accent can be a letter without a width. It goes where the one before it went.
        if along.hypot() > 0.01 * letter.size {
            degrees = along.y.atan2(along.x).to_degrees().round() as i64;
        }
        directions.entry((degrees.abs(), degrees)).or_default().push(letter);
    }
    let texts = directions.into_iter().map(|((_, degrees), mut letters)| {
        let back = Affine::rotate(-(degrees as f64).to_radians());
        for letter in &mut letters {
            (letter.start, letter.end) = (back * letter.start, back * letter.end);
        }
        level_lines(letters)
    });
    texts.filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n")
}

fn level_lines(mut level: Vec<Letter>) -> String {
    // Letters of two sizes on one line rarely stand at exactly the same height.
    level.sort_by(|a, b| a.start.y.total_cmp(&b.start.y));
    let mut rows: Vec<Vec<Letter>> = Vec::new();
    for letter in level {
        match rows.last_mut() {
            Some(row) if is_same_row(row, &letter) => row.push(letter),
            _ => rows.push(vec![letter]),
        }
    }
    let width = usual_width(&rows);
    let left = rows.iter().flatten().map(|it| it.start.x).fold(f64::INFINITY, f64::min);
    let mut text = String::new();
    let mut last: Option<(f64, f64)> = None;
    for mut row in rows {
        row.sort_by(|a, b| a.start.x.total_cmp(&b.start.x));
        let line = line_of(&row, left, width);
        if line.is_empty() {
            continue;
        }
        let (y, size) = (row[0].start.y, row.iter().map(|it| it.size).fold(0.0, f64::max));
        if last.is_some_and(|(above, before)| y - above > 2.0 * size.max(before)) {
            text.push('\n');
        }
        last = Some((y, size));
        text.push_str(&line);
        text.push('\n');
    }
    text.trim_end().into()
}

/// A row is as high as its first letter says. A small number above the line still belongs to it.
fn is_same_row(row: &[Letter], letter: &Letter) -> bool {
    let first = &row[0];
    letter.start.y - first.start.y < 0.35 * first.size.max(letter.size)
}

/// How wide most letters are, which is how wide a letter of the text is.
fn usual_width(rows: &[Vec<Letter>]) -> f64 {
    let widths = rows.iter().flatten().map(|it| (it.end.x - it.start.x) / count(it) as f64);
    let mut widths: Vec<f64> = widths.filter(|width| *width > 0.0).collect();
    widths.sort_by(f64::total_cmp);
    widths.get(widths.len() / 2).copied().unwrap_or(1.0).max(0.1)
}

fn count(letter: &Letter) -> usize {
    letter.text.chars().count().max(1)
}

fn line_of(row: &[Letter], left: f64, width: f64) -> String {
    let (mut line, mut length) = (String::new(), 0);
    let mut before: Option<&Letter> = None;
    for letter in row {
        // Some programs make letters bold by drawing them twice.
        let is_again = before.is_some_and(|it| {
            it.text == letter.text && (letter.start.x - it.start.x).abs() < 0.1 * it.size
        });
        if is_again {
            continue;
        }
        let gap = before.map_or(f64::INFINITY, |it| letter.start.x - it.end.x);
        let size = before.map_or(letter.size, |it| it.size.min(letter.size));
        let spaces = if gap > COLUMN_GAP * size {
            let column = ((letter.start.x - left) / width).round() as usize;
            // Two at least, because one is only a space.
            let least = if before.is_some() { 2 } else { 0 };
            column.min(MAX_COLUMN).saturating_sub(length).max(least)
        } else {
            usize::from(gap > GAP * size && !line.ends_with(' ') && letter.text != " ")
        };
        line.extend(std::iter::repeat_n(' ', spaces));
        line.push_str(&letter.text);
        length += spaces + count(letter);
        // A space that is drawn says nothing about where the next column begins.
        if !letter.text.trim().is_empty() || before.is_none() {
            before = Some(letter);
        }
    }
    line.trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text at a place, with letters that are 5 wide and 10 high.
    fn at(x: f64, y: f64, text: &str) -> Vec<Letter> {
        let letters = text.chars().enumerate().map(|(index, letter)| {
            let start = Point::new(x + index as f64 * 5.0, y);
            let end = Point::new(start.x + 5.0, y);
            Letter { text: letter.into(), start, end, size: 10.0 }
        });
        letters.collect()
    }

    #[test]
    fn a_table_keeps_its_columns_whatever_comes_first_in_the_file() {
        let parts = [
            at(150.0, 40.0, "7.50"),
            at(0.0, 40.0, "Tea"),
            at(0.0, 10.0, "What"),
            at(150.0, 10.5, "Price"),
            at(0.0, 25.0, "Oak shelf"),
            at(150.0, 25.0, "120.00"),
        ];
        let text = lines_of(parts.concat());
        let gap = |count| " ".repeat(count);
        let rows = [
            format!("What{}Price", gap(26)),
            format!("Oak shelf{}120.00", gap(21)),
            format!("Tea{}7.50", gap(27)),
        ];
        assert_eq!(text, rows.join("\n"));
    }

    #[test]
    fn words_come_apart_also_without_a_space_in_the_file() {
        assert_eq!(lines_of([at(0.0, 0.0, "two"), at(18.0, 0.0, "words")].concat()), "two words");
        assert_eq!(lines_of([at(0.0, 0.0, "one"), at(15.5, 0.0, "word")].concat()), "oneword");
        assert_eq!(lines_of(at(0.0, 0.0, "with a space")), "with a space");
        let far = [at(0.0, 0.0, "Title"), at(0.0, 50.0, "Text")].concat();
        assert_eq!(lines_of(far), "Title\n\nText");
    }

    #[test]
    fn a_letter_that_is_drawn_twice_is_read_once() {
        let twice = at(0.0, 0.0, "Total").into_iter().flat_map(|letter| {
            let start = Point::new(letter.start.x + 0.3, 0.0);
            [letter.clone(), Letter { start, ..letter }]
        });
        assert_eq!(lines_of(twice.collect()), "Total");
        assert_eq!(lines_of(at(0.0, 0.0, "1100")), "1100");
    }

    #[test]
    fn turned_letters_come_after_the_others() {
        let up = |index: usize, letter: char| Letter {
            text: letter.into(),
            start: Point::new(0.0, 100.0 - index as f64 * 5.0),
            end: Point::new(0.0, 95.0 - index as f64 * 5.0),
            size: 10.0,
        };
        let side = "Draft".chars().enumerate().map(|(index, letter)| up(index, letter));
        let letters = side.chain(at(20.0, 90.0, "Plan")).collect();
        assert_eq!(lines_of(letters), "Plan\nDraft");
        assert_eq!(lines_of(Vec::new()), "");
    }

    #[test]
    fn a_page_that_is_turned_reads_the_same() {
        let table = [at(0.0, 10.0, "What"), at(150.0, 10.0, "Price"), at(0.0, 25.0, "Tea")];
        let table = [table.concat(), at(150.0, 25.0, "7.50")].concat();
        let turned = |degrees: f64| {
            let turn = Affine::rotate(degrees.to_radians());
            let letters = table.iter().cloned().map(|it| Letter {
                start: turn * it.start,
                end: turn * it.end,
                ..it
            });
            lines_of(letters.collect())
        };
        for degrees in [3.0, 90.0, 180.0, -90.0] {
            assert_eq!(turned(degrees), lines_of(table.clone()), "{degrees}");
        }
    }
}

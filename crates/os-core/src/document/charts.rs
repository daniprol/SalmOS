//! The charts that an Excel file has. They stand between the names at the start of a book, one line for each series, in
//! the words that Excel has for them: `Tea, bars`, then `=SERIES(Sum!$B$1,Sum!$A$2:$A$9,Sum!$B$2:$B$9,1)`, then the
//! sheet that shows it. So the cells of a chart follow new rows and new names of sheets like all other formulas.

use super::cells::{CELL, cells_of};
use super::{Line, LineKind};

const START: &str = "=SERIES(";
const BARS: &str = "bars";
const LINE: &str = "line";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Chart {
    pub name: String,
    pub series: Vec<Series>,
}

/// Numbers that belong together. Each part is a name of cells with its sheet, or empty. The name can also be a text
/// such as `"Tea"`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Series {
    /// Otherwise it is a line.
    pub has_bars: bool,
    pub name: String,
    pub labels: String,
    pub values: String,
}

pub fn is_chart(line: &Line) -> bool {
    line.kind == LineKind::Name && line.text.contains(&format!("{CELL}{START}"))
}

/// The lines of a chart on a sheet.
pub fn lines_for(chart: &Chart, sheet: &str) -> Vec<Line> {
    let line = |(number, series): (usize, &Series)| {
        let Series { has_bars, name, labels, values } = series;
        let kind = if *has_bars { BARS } else { LINE };
        let formula = format!("{START}{name},{labels},{values},{number})");
        let text = [&chart.name, &formula, sheet, kind].join(&CELL.to_string());
        Line { kind: LineKind::Name, ..Line::from(&*text.replace('\n', " ")) }
    };
    (1..).zip(&chart.series).map(line).collect()
}

/// The charts on a sheet, in the order of the file.
pub fn charts_on(lines: &[Line], sheet: &str) -> Vec<Chart> {
    let mut charts: Vec<Chart> = Vec::new();
    for line in lines.iter().take_while(|line| line.kind == LineKind::Name) {
        let parts = cells_of(&line.text, CELL);
        let [name, formula, home, kind] = &parts[..] else { continue };
        let Some(inside) = formula.strip_prefix(START).and_then(|it| it.strip_suffix(')')) else {
            continue;
        };
        let parts = arguments(inside);
        let ([title, labels, values, number], true) = (&parts[..], home == sheet) else { continue };
        let [title, labels, values] = [title, labels, values].map(|part| part.to_string());
        if *number == "1" || charts.is_empty() {
            charts.push(Chart { name: name.clone(), series: Vec::new() });
        }
        if let Some(chart) = charts.last_mut() {
            chart.series.push(Series { has_bars: kind == BARS, name: title, labels, values });
        }
    }
    charts
}

/// Takes `a,"b,c",'d,e'!A1` apart. Commas in names, texts and brackets are no ends.
fn arguments(inside: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut depth, mut quote) = (0, 0_usize, None);
    for (at, letter) in inside.char_indices() {
        match (quote, letter) {
            (Some(open), _) if letter == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(letter),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, ',') if depth == 0 => {
                parts.push(&inside[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&inside[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charts_come_back_from_their_lines() {
        let series = |name: &str, has_bars| Series {
            has_bars,
            name: name.into(),
            labels: String::new(),
            values: "'Tea, etc'!$B$2:$B$9".into(),
        };
        let first = Chart {
            name: "Tea".into(),
            series: vec![series("\"a \"\"b\"\", c\"", true), series("Sum!B1", false)],
        };
        let second = Chart { series: vec![series("", true)], ..first.clone() };
        let mut lines = lines_for(&first, "Sum");
        lines.extend(lines_for(&second, "Sum"));
        lines.extend(lines_for(&second, "Other"));
        assert!(lines.iter().all(is_chart));
        assert_eq!(charts_on(&lines, "Sum"), [first, second.clone()]);
        assert_eq!(charts_on(&lines, "Other"), [second]);
        assert!(charts_on(&lines, "").is_empty());
    }

    #[test]
    fn other_names_are_no_charts() {
        let line = |text: &str| Line { kind: LineKind::Name, ..Line::from(text) };
        let lines = [line("Rate\u{1f}=2\u{1f}"), line("x\u{1f}=SERIES(a\u{1f}Sum\u{1f}bars")];
        assert!(!is_chart(&lines[0]));
        assert!(charts_on(&lines, "Sum").is_empty());
    }
}

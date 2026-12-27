//! The charts on a sheet, as far as somebody needs them to draw a simple one: which cells have the numbers, the texts
//! below them and the names. The numbers that a chart has with it can be old, so nobody gets them.

use crate::Refused;
use crate::book::{Book, Sheet, relations};
use crate::xml::{self, find_all};

/// The kinds that compare numbers. All others show how something goes on.
const BARS: [&str; 6] =
    ["barChart", "bar3DChart", "pieChart", "pie3DChart", "ofPieChart", "doughnutChart"];
const LINES: [&str; 9] = [
    "lineChart",
    "line3DChart",
    "areaChart",
    "area3DChart",
    "scatterChart",
    "bubbleChart",
    "radarChart",
    "stockChart",
    "surfaceChart",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Chart {
    /// Its title, or else the name that the program has given to it.
    pub name: String,
    pub series: Vec<Series>,
}

/// Numbers that belong together, such as all bars of one color. Each is a formula, or empty.
#[derive(Debug, Clone, PartialEq)]
pub struct Series {
    pub has_bars: bool,
    /// Also a text such as `"Tea"`.
    pub name: String,
    pub labels: String,
    pub values: String,
}

/// Newer kinds, such as a waterfall, have another format and are left out.
pub fn read(book: &mut Book, sheet: &Sheet) -> Result<Vec<Chart>, Refused> {
    let mut charts = Vec::new();
    for drawing in relations(&mut book.package, &sheet.part)? {
        let part = drawing.part.filter(|part| drawing.kind == "drawing" && book.package.has(part));
        let Some(part) = part else { continue };
        let parts = relations(&mut book.package, &part)?;
        let drawing = book.package.read(&part)?;
        for frame in find_all(&drawing, "graphicFrame")? {
            let charted = find_all(frame.inner, "chart")?;
            let id = charted.first().and_then(|chart| chart.tag.relation());
            let part = parts.iter().find(|part| Some(&*part.id) == id && part.kind == "chart");
            let part = part.and_then(|part| part.part.clone());
            let Some(part) = part.filter(|part| book.package.has(part)) else { continue };
            let xml = book.package.read(&part)?;
            let object = find_all(frame.inner, "cNvPr")?;
            let object = object.first().and_then(|object| object.tag.get("name"));
            let name = title(&xml)?.or(object.map(String::from)).unwrap_or_default();
            charts.push(Chart { name, series: series_in(&xml)? });
        }
    }
    charts.retain(|chart| !chart.series.is_empty());
    Ok(charts)
}

/// The words above the chart. They can be in a cell, and then the chart has a copy of them.
fn title(xml: &str) -> Result<Option<String>, Refused> {
    // The axes in the plot have titles too.
    let without_plot = xml::replace(xml, "plotArea", |_| Ok(Some(String::new())))?;
    let mut words = String::new();
    if let Some(title) = find_all(&without_plot, "title")?.first() {
        for name in ["t", "v"] {
            for piece in find_all(title.inner, name)? {
                words.push_str(&xml::text(piece.inner)?);
            }
        }
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Some(words).filter(|words| !words.is_empty()))
}

fn series_in(xml: &str) -> Result<Vec<Series>, Refused> {
    let kinds = BARS.iter().map(|kind| (kind, true)).chain(LINES.iter().map(|kind| (kind, false)));
    let mut all = Vec::new();
    for (kind, has_bars) in kinds {
        for chart in find_all(xml, kind)? {
            for series in find_all(chart.inner, "ser")? {
                let values = formula_in(series.inner, &["val", "yVal"])?;
                if values.is_empty() {
                    continue;
                }
                let labels = formula_in(series.inner, &["cat", "xVal"])?;
                let name = formula_in(series.inner, &["tx"])?;
                let name = if name.is_empty() { words_of_name(series.inner)? } else { name };
                all.push(Series { has_bars, name, labels, values });
            }
        }
    }
    Ok(all)
}

/// The cells that the first of these elements is about.
fn formula_in(series: &str, names: &[&str]) -> Result<String, Refused> {
    for name in names {
        for part in find_all(series, name)? {
            if let Some(formula) = find_all(part.inner, "f")?.first() {
                return Ok(xml::text(formula.inner)?);
            }
        }
    }
    Ok(String::new())
}

/// A name that is in no cell, as a formula.
fn words_of_name(series: &str) -> Result<String, Refused> {
    let Some(name) = find_all(series, "tx")?.into_iter().next() else { return Ok(String::new()) };
    let words =
        find_all(name.inner, "v")?.first().map(|words| xml::text(words.inner)).transpose()?;
    Ok(words.map_or_else(String::new, |words| format!("\"{}\"", words.replace('"', "\"\""))))
}

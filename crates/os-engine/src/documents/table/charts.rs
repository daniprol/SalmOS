//! The charts of an Excel file, with the numbers that are in their cells now.

use os_core::OsError;
use os_core::document::charts::{Series, charts_on};
use os_core::document::content::Content;
use os_core::document::results::shown_in;
use os_core::document::sheets::split_sheet;
use serde_json::{Value, json};

use super::super::Document;
use super::reading::{Part, Table};

/// An app gets them each time that something changes, and more is no help in a small picture.
const MOST_CHARTS: usize = 12;
const MOST_SERIES: usize = 8;
const MOST_VALUES: usize = 400;

impl Document {
    /// What an app needs to draw the charts on a sheet.
    pub(super) fn about_charts(&self, sheet: &str) -> Vec<Value> {
        let charts = charts_on(self.lines(), sheet).into_iter();
        let charts = charts.filter_map(|chart| {
            let series = chart.series.iter().filter_map(|series| self.about_series(series));
            let series: Vec<Value> = series.take(MOST_SERIES).collect();
            // A newer kind of reference, or cells that are gone.
            (!series.is_empty()).then(|| json!({ "name": chart.name, "series": series }))
        });
        charts.take(MOST_CHARTS).collect()
    }

    fn about_series(&self, series: &Series) -> Option<Value> {
        let (table, part) = self.charted(&series.values).ok()?;
        let values = table.contents(&self.calculated.results, part).flatten();
        let values = values.map(|content| match content {
            Content::Number(number) => number,
            _ => 0.0,
        });
        let values: Vec<f64> = values.take(MOST_VALUES).collect();
        let name = match series.name.strip_prefix('"').and_then(|it| it.strip_suffix('"')) {
            Some(words) => words.replace("\"\"", "\""),
            None => self.words_in(&series.name).join(" "),
        };
        Some(json!({
            "kind": if series.has_bars { "bars" } else { "line" },
            "name": name,
            "labels": self.words_in(&series.labels),
            "values": values,
        }))
    }

    /// The cells that a chart is about, such as `'My prices'!$B$2:$B$9`.
    fn charted(&self, cells: &str) -> Result<(Table<'_>, Part), OsError> {
        let (sheet, cells) = split_sheet(cells);
        let table = self.table(sheet.as_deref().unwrap_or_default())?;
        let part = table.part(&cells.replace('$', ""))?;
        Ok((table, part))
    }

    /// The words in some cells as they show, so a day is no number here.
    fn words_in(&self, cells: &str) -> Vec<String> {
        let Ok((table, part)) = self.charted(cells) else { return Vec::new() };
        let mut words = Vec::new();
        for row in table.rows().iter().take(part.rows.end).skip(part.rows.start) {
            let cells = table.cells(row);
            let shown = self.calculated.results.get(table.first + row.start);
            for column in part.columns.clone().take(MOST_VALUES) {
                let shown = shown.and_then(|shown| shown_in(shown, column));
                let typed = || cells.get(column).cloned().unwrap_or_default();
                words.push(shown.map_or_else(typed, |shown| shown.text.clone()));
            }
            if words.len() >= MOST_VALUES {
                break;
            }
        }
        words.truncate(MOST_VALUES);
        words
    }
}

//! The numbers of a small chart, and where they go: lines for how something goes on, and bars to compare a few
//! numbers. [`super::plot`] draws them.

use super::*;
use crate::text::measure;
use crate::theme::readable::contrast;

const LINE_H: f32 = 48.;
const BARS_H: f32 = 112.;
/// With several rows there is more to see.
const SEVERAL_H: f32 = 120.;
/// Between the chart and its labels.
pub(super) const LABEL_GAP: f32 = 4.;
/// The square before a name above the chart, and the space around it.
pub(super) const SWATCH: f32 = 9.;
const BEFORE_NAME: f32 = 5.;
const AFTER_NAME: f32 = 14.;
/// The least distance between two points, and between two bars.
const LEAST_STEP: f32 = 2.;
const LEAST_SLOT: f32 = 4.;
/// For several rows, always in this order. Neighbours can be told apart by people who see few colors too.
const ON_LIGHT: [Rgba; 8] = [
    hex(0x257de0),
    hex(0xf47230),
    hex(0x00b894),
    hex(0xf2a600),
    hex(0xee7fac),
    hex(0x008a17),
    hex(0x6a4ce2),
    hex(0xec4647),
];
const ON_DARK: [Rgba; 8] = [
    hex(0x338ced),
    hex(0xe76624),
    hex(0x00a888),
    hex(0xd28e05),
    hex(0xe24d8b),
    hex(0x0aac23),
    hex(0x9887ef),
    hex(0xeb6263),
];

/// Numbers that belong together, in the order of time.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChartRow<'a> {
    pub label: &'a str,
    pub values: &'a [f64],
    pub tone: Option<ToneLook>,
}

#[derive(Debug, Clone, Default)]
pub struct Chart<'a> {
    pub has_bars: bool,
    pub rows: Vec<ChartRow<'a>>,
    /// Below the chart, spread over its width.
    pub labels: &'a [String],
    /// The value at the top edge. Without it that is the largest value.
    pub max: Option<f64>,
    /// A dashed line at this value.
    pub limit: Option<f64>,
    /// The height of the drawing, without its labels and names.
    pub h: Option<f32>,
}

impl Chart<'_> {
    pub fn height(&self, t: &Theme) -> f32 {
        let usual = match (self.has_bars, self.has_names()) {
            (true, _) => BARS_H,
            (false, true) => SEVERAL_H,
            (false, false) => LINE_H,
        };
        self.h.unwrap_or(usual) + self.above(t) + self.below(t)
    }

    /// Several rows have their names above them.
    pub fn has_names(&self) -> bool {
        self.rows.len() > 1
    }

    fn above(&self, t: &Theme) -> f32 {
        if self.has_names() { label_h(t) + LABEL_GAP * 2. } else { 0. }
    }

    fn below(&self, t: &Theme) -> f32 {
        if self.labels.is_empty() { 0. } else { label_h(t) + LABEL_GAP }
    }

    /// The place for the lines or bars.
    pub fn plot(&self, t: &Theme, r: Rect) -> Rect {
        let above = self.above(t);
        rect(r.x, r.y + above, r.w, (r.h - above - self.below(t)).max(0.))
    }

    /// Where the names are, each with its square before it.
    pub(super) fn names(&self, t: &Theme, r: Rect) -> Vec<Rect> {
        let mut x = r.x;
        let place = |row: &ChartRow| {
            let w = SWATCH + BEFORE_NAME + measure(row.label, t.small).ceil() + 1.;
            let place = rect(x, r.y, w.min((r.right() - x).max(0.)), label_h(t));
            x += w + AFTER_NAME;
            place
        };
        if self.has_names() { self.rows.iter().map(place).collect() } else { Vec::new() }
    }

    /// The room for the words of a name.
    pub(super) fn words_of(name: Rect) -> Rect {
        let before = SWATCH + BEFORE_NAME;
        rect(name.x + before, name.y, (name.w - before).max(0.), name.h)
    }

    /// How many points or bars there are next to each other.
    pub fn count(&self) -> usize {
        self.rows.iter().map(|row| row.values.len()).max().unwrap_or(0)
    }

    /// The bar or the point at this place in its [`Chart::plot`], and its row.
    pub fn at(&self, plot: Rect, x: f32, y: f32) -> Option<(usize, usize)> {
        let (count, rows) = (self.count(), self.rows.len());
        let is_in = x >= plot.x && x < plot.right() && y >= plot.y && y < plot.bottom();
        if !is_in || count == 0 {
            return None;
        }
        let along = (x - plot.x) / plot.w;
        if self.has_bars {
            let place = along * count as f32;
            let index = (place as usize).min(count - 1);
            let row = ((place - index as f32) * rows as f32) as usize;
            return Some((index, row.min(rows - 1)));
        }
        let index = (along * (count - 1) as f32).round() as usize;
        let far = |row: &ChartRow| {
            let value = row.values.get(index).copied().map_or(f32::MAX, |it| self.share(it));
            (plot.bottom() - plot.h * value - y).abs()
        };
        let nearest = (0..rows).min_by(|a, b| far(&self.rows[*a]).total_cmp(&far(&self.rows[*b])));
        Some((index, nearest?))
    }

    /// What the numbers at this place are, such as `May: Income 1240, Costs 800`.
    pub fn words_at(&self, index: usize) -> String {
        let label = self.labels.get(index).filter(|_| self.labels.len() == self.count());
        let number = |row: &ChartRow| {
            let value = plain(*row.values.get(index)?);
            Some(if self.has_names() { format!("{} {value}", row.label) } else { value })
        };
        let numbers: Vec<_> = self.rows.iter().filter_map(number).collect();
        match label {
            Some(label) if !label.is_empty() => format!("{label}: {}", numbers.join(", ")),
            _ => numbers.join(", "),
        }
    }

    /// The color of a row. The only one has that of its theme, unless it has a tone.
    pub(super) fn color(&self, t: &Theme, index: usize, on_dark: bool) -> Option<Rgba> {
        let tone = self.rows.get(index)?.tone;
        match tone {
            Some(look) if on_dark => Some(look.color.mix(WHITE, 0.45)),
            Some(look) => Some(t.tone_ink(&look)),
            None if !self.has_names() => None,
            None => Some((if on_dark { ON_DARK } else { ON_LIGHT })[index % ON_LIGHT.len()]),
        }
    }

    /// The values at the lower and at the upper edge. Zero is always between them, and they are never the same, so
    /// that they can divide.
    fn ends(&self) -> (f64, f64) {
        let limit = self.limit.map_or(0., sane);
        let values = self.rows.iter().flat_map(|row| row.values).copied().map(sane);
        let low = values.clone().fold(0., f64::min);
        let top = self.max.map_or_else(|| values.fold(limit.max(0.), f64::max), sane).max(0.);
        (low, if top > low { top } else { 1. })
    }

    /// How high a value is, between 0 and 1.
    pub(super) fn share(&self, value: f64) -> f32 {
        let (low, top) = self.ends();
        ((sane(value) - low) / (top - low)).clamp(0., 1.) as f32
    }

    /// How many values a drawing that is this wide can show.
    pub(super) fn most_in(&self, w: f32) -> usize {
        let least = if self.has_bars { LEAST_SLOT * self.rows.len() as f32 } else { LEAST_STEP };
        (w / least) as usize
    }

    /// How high the values of each row are. Where there are more than `most`, neighbours become one, and the one
    /// that is furthest from zero counts.
    pub fn shares(&self, most: usize) -> Vec<Vec<f32>> {
        let together = self.count().div_ceil(most.max(1)).max(1);
        let furthest = |one: f64, other: f64| if other.abs() > one.abs() { other } else { one };
        let (low, top) = self.ends();
        let share = |value: f64| ((value - low) / (top - low)).clamp(0., 1.) as f32;
        let shares = |row: &ChartRow| {
            let parts = row.values.chunks(together);
            parts.map(|part| share(part.iter().copied().map(sane).fold(0., furthest))).collect()
        };
        self.rows.iter().map(shares).collect()
    }
}

impl Theme {
    /// Whether pages are dark, as in a theme for people who see little.
    pub(super) fn is_dark(&self) -> bool {
        contrast(self.paper(), WHITE) > contrast(self.paper(), BLACK)
    }
}

/// What is no number counts as nothing.
fn sane(value: f64) -> f64 {
    if value.is_finite() { value } else { 0. }
}

/// With two decimals at most, and none that say nothing.
fn plain(value: f64) -> String {
    let text = format!("{:.2}", sane(value));
    text.trim_end_matches('0').trim_end_matches('.').into()
}

pub(super) fn label_h(t: &Theme) -> f32 {
    (t.small.size * 1.4).ceil()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars<'a>(rows: &[&'a [f64]]) -> Chart<'a> {
        let row = |values: &&'a [f64]| ChartRow { label: "Costs", values, tone: None };
        Chart { has_bars: true, rows: rows.iter().map(row).collect(), ..Chart::default() }
    }

    /// Of the only row.
    fn shares(chart: &Chart, most: usize) -> Vec<f32> {
        chart.shares(most).remove(0)
    }

    #[test]
    fn the_highest_value_reaches_the_top() {
        assert_eq!(shares(&bars(&[&[1., 4., 2.]]), 10), [0.25, 1., 0.5]);
        let with_limit = Chart { limit: Some(8.), ..bars(&[&[2., 4.]]) };
        assert_eq!(shares(&with_limit, 10), [0.25, 0.5]);
        let with_max = Chart { max: Some(2.), ..bars(&[&[1., 4.]]) };
        assert_eq!(shares(&with_max, 10), [0.5, 1.]);
        // All rows have the same scale.
        assert_eq!(bars(&[&[1.], &[4., 2.]]).shares(10), [vec![0.25], vec![1., 0.5]]);
    }

    #[test]
    fn values_below_zero_have_room_below_it() {
        let both = bars(&[&[3., -1., 0.]]);
        assert_eq!(shares(&both, 10), [1., 0., 0.25]);
        assert_eq!((both.share(0.), both.share(9.)), (0.25, 1.));
        assert_eq!(shares(&bars(&[&[-1., -2.]]), 10), [0.5, 0.]);
        // The one that is furthest from zero stays.
        assert_eq!(shares(&bars(&[&[1., -3., 3., 1.]]), 2), [0., 1.]);
    }

    #[test]
    fn many_values_become_few_and_keep_their_peaks() {
        let mut values = vec![1.; 10_000];
        values[7] = 100.;
        let shares = shares(&bars(&[&values]), 100);
        assert_eq!((shares.len(), shares[0]), (100, 1.));
    }

    #[test]
    fn what_is_no_number_counts_as_nothing() {
        let odd = [f64::NAN, f64::INFINITY, 0.];
        assert_eq!(shares(&bars(&[&odd]), 10), [0.; 3]);
        assert!(shares(&bars(&[&[]]), 0).is_empty());
        assert!(bars(&[]).shares(10).is_empty());
        let odd = Chart { max: Some(f64::NAN), limit: Some(-1.), ..bars(&[&[5.]]) };
        assert_eq!(shares(&odd, 10), [1.]);
    }

    #[test]
    fn the_mouse_finds_a_bar_or_the_nearest_line() {
        let theme = &all()[0];
        let labels = ["May".to_string(), "June".into()];
        let both = Chart { labels: &labels, ..bars(&[&[10., 1.], &[2., 8.5]]) };
        let r = rect(0., 0., 200., both.height(theme));
        let plot = both.plot(theme, r);
        assert_eq!(both.at(plot, 10., plot.bottom() - 1.), Some((0, 0)));
        assert_eq!(both.at(plot, 190., plot.bottom() - 1.), Some((1, 1)));
        assert_eq!(both.at(plot, 10., 1.), None);
        assert_eq!(both.words_at(1), "June: Costs 1, Costs 8.5");

        let lines = Chart { has_bars: false, ..both };
        assert_eq!(lines.at(plot, 5., plot.y + 2.), Some((0, 0)));
        assert_eq!(lines.at(plot, 5., plot.bottom() - 10.), Some((0, 1)));
        assert_eq!(lines.at(plot, 195., plot.bottom() - 10.), Some((1, 0)));
    }
}

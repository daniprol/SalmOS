//! Small charts: a line for how something goes on, and bars to compare a few numbers.

use vello_cpu::kurbo::BezPath;

use super::*;
use crate::text::measure;

const LINE_H: f32 = 48.;
const BARS_H: f32 = 112.;
/// Between the chart and its labels.
const LABEL_GAP: f32 = 4.;
/// Between two labels.
const LABEL_SPACE: f32 = 10.;
/// The least distance between two points, and between two bars.
const LEAST_STEP: f32 = 2.;
const LEAST_SLOT: f32 = 4.;
const MOST_BAR_W: f32 = 44.;

/// The numbers, in the order of time.
#[derive(Debug, Clone, Copy)]
pub struct Chart<'a> {
    pub has_bars: bool,
    pub values: &'a [f64],
    /// Below the chart, spread over its width.
    pub labels: &'a [String],
    /// The value at the top edge. Without it that is the largest value.
    pub max: Option<f64>,
    /// A dashed line at this value.
    pub limit: Option<f64>,
}

impl Chart<'_> {
    pub fn height(&self, t: &Theme) -> f32 {
        let labels = if self.labels.is_empty() { 0. } else { LABEL_GAP + label_h(t) };
        labels + if self.has_bars { BARS_H } else { LINE_H }
    }

    /// The values at the lower and at the upper edge. Zero is always between them, and they are never the same, so
    /// that they can divide.
    fn ends(&self) -> (f64, f64) {
        let limit = self.limit.map_or(0., sane);
        let values = self.values.iter().copied().map(sane);
        let low = values.clone().fold(0., f64::min);
        let top = self.max.map_or_else(|| values.fold(limit.max(0.), f64::max), sane).max(0.);
        (low, if top > low { top } else { 1. })
    }

    /// How high a value is, between 0 and 1.
    fn share(&self, value: f64) -> f32 {
        let (low, top) = self.ends();
        ((sane(value) - low) / (top - low)).clamp(0., 1.) as f32
    }

    /// How high each value is. Where there are more than `most`, neighbours become one, and the one that is furthest
    /// from zero counts.
    pub fn shares(&self, most: usize) -> Vec<f32> {
        let together = self.values.len().div_ceil(most.max(1)).max(1);
        let furthest = |one: f64, other: f64| if other.abs() > one.abs() { other } else { one };
        let (low, top) = self.ends();
        let share = |value: f64| ((value - low) / (top - low)).clamp(0., 1.) as f32;
        let parts = self.values.chunks(together);
        parts.map(|part| share(part.iter().copied().map(sane).fold(0., furthest))).collect()
    }
}

/// What is no number counts as nothing.
fn sane(value: f64) -> f64 {
    if value.is_finite() { value } else { 0. }
}

fn label_h(t: &Theme) -> f32 {
    (t.small.size * 1.4).ceil()
}

impl Ui<'_> {
    pub fn chart(&mut self, r: Rect, chart: &Chart) {
        let t = self.theme;
        let labels_h = if chart.labels.is_empty() { 0. } else { LABEL_GAP + label_h(t) };
        let mut plot = rect(r.x, r.y, r.w, r.h - labels_h);
        if t.is_classic() && !chart.has_bars {
            plot = self.monitor(plot);
        }
        // The upper edge of the highest line or bar is still inside.
        let room = rect(plot.x, plot.y + 2., plot.w, plot.h - 2.);
        if room.w < 1. || room.h < 1. {
            return;
        }
        if chart.has_bars {
            self.bars(room, &chart.shares((room.w / LEAST_SLOT) as usize), chart.share(0.));
        } else {
            self.curve(room, &chart.shares((room.w / LEAST_STEP) as usize), chart.share(0.));
        }
        if let Some(limit) = chart.limit {
            let y = room.bottom() - room.h * chart.share(limit);
            self.dashes(room, y);
        }
        let below = rect(r.x, r.bottom() - label_h(t), r.w, label_h(t));
        self.chart_labels(below, chart);
    }

    /// Classic themes show measurements on a dark screen with a grid. Returns the screen.
    fn monitor(&mut self, r: Rect) -> Rect {
        self.canvas.skin(r, &self.theme.field.normal);
        let screen = r.inset(2.);
        self.canvas.rect(screen, BLACK);
        let (green, step, line) = (hex(0x005c00), 12., self.canvas.hair(1.));
        let mut x = screen.right() - step;
        while x > screen.x {
            self.canvas.rect(rect(x, screen.y, line, screen.h), green);
            x -= step;
        }
        let mut y = screen.bottom() - step;
        while y > screen.y {
            self.canvas.rect(rect(screen.x, y, screen.w, line), green);
            y -= step;
        }
        screen
    }

    /// `zero` is how high nothing is, which is above the lower edge when some values are below zero.
    fn curve(&mut self, r: Rect, shares: &[f32], zero: f32) {
        let t = self.theme;
        let (color, width, below) = match t.family {
            Family::Win95 | Family::Xp => (hex(0x00ff00), 1.25, Fill::None),
            Family::Contrast => (t.accent, 2.5, Fill::None),
            Family::Pop => (t.text, 2.5, t.bar_fill.fill.clone()),
            Family::Manga => (t.text, 2.5, t.bar_fill.fill.clone()),
            _ => (t.accent, 1.75, two(t.accent.alpha(24), t.accent.alpha(3))),
        };
        if !t.is_classic() {
            self.zero_line(r, zero);
        }
        // One value is a level line.
        let points = if shares.len() == 1 { [shares[0]; 2].to_vec() } else { shares.to_vec() };
        let Some(first) = points.first() else { return };
        let step = r.w / (points.len() - 1) as f32;
        let y = |share: f32| (r.h - width / 2. - (r.h - width) * share) as f64;
        let mut line = BezPath::new();
        line.move_to((0., y(*first)));
        for (index, share) in points.iter().enumerate().skip(1) {
            line.line_to(((index as f32 * step) as f64, y(*share)));
        }
        if below != Fill::None {
            let mut area = line.clone();
            let ground = (r.h * (1. - zero)) as f64;
            area.line_to((r.w as f64, ground));
            area.line_to((0., ground));
            area.close_path();
            self.canvas.path(&area, r.x, r.y, 1., &below);
        }
        self.canvas.clip(r.grow(1.), [0.; 4]);
        self.canvas.stroke(&line, r.x, r.y, 1., width, color);
        self.canvas.unclip();
    }

    fn zero_line(&mut self, r: Rect, zero: f32) {
        let line = self.canvas.hair(self.theme.line_w());
        let y = (r.bottom() - r.h * zero).round() - line;
        self.canvas.rect(rect(r.x, y, r.w, line), self.theme.line);
    }

    fn bars(&mut self, r: Rect, shares: &[f32], zero: f32) {
        let t = self.theme;
        let slot = r.w / shares.len().max(1) as f32;
        let w = (slot * 0.68).round().clamp(2., MOST_BAR_W);
        let mut look = t.bar_fill.clone().flat();
        let round = if w < 8. { 0. } else { look.radius[0].min(4.) };
        match (t.family, &look.fill) {
            // Its light is for a lying bar.
            (Family::Xp, Fill::Down(stops)) => look.fill = Fill::Across(stops.clone()),
            (Family::Manga, _) => look.border = (2., t.text.into()),
            _ => {}
        }
        if w < 6. {
            look = skin(t.accent, t.text);
        }
        let ground = (r.bottom() - r.h * zero).round();
        for (index, share) in shares.iter().enumerate().filter(|(_, share)| **share != zero) {
            let x = (r.x + slot * (index as f32 + 0.5) - w / 2.).round();
            // Little is still more than nothing.
            let h = (r.h * (share - zero).abs()).round().max(2.);
            let (y, radius) = if *share > zero {
                (ground - h, [round, round, 0., 0.])
            } else {
                (ground, [0., 0., round, round])
            };
            look.radius = if w < 6. { look.radius } else { radius };
            self.canvas.skin(rect(x, y, w, h), &look);
        }
        self.zero_line(r, zero);
    }

    fn dashes(&mut self, r: Rect, y: f32) {
        let (color, h) = (self.theme.warn, if self.theme.is_bold() { 2. } else { 1. });
        let mut x = r.x;
        while x < r.right() {
            self.canvas.rect(rect(x, y.round(), (r.right() - x).min(5.), h), color);
            x += 9.;
        }
    }

    /// Leaves out some when there is no room for all. The last one always stays.
    fn chart_labels(&mut self, r: Rect, chart: &Chart) {
        let Chart { labels, values, has_bars, .. } = *chart;
        let t = self.theme;
        let widest = labels.iter().map(|label| measure(label, t.small)).fold(1., f32::max);
        let most = ((r.w + LABEL_SPACE) / (widest + LABEL_SPACE)).floor().max(1.) as usize;
        let every = labels.len().div_ceil(most).max(1);
        // Bars have theirs in the middle. The ends of a line are the ends of its labels.
        let in_slots = has_bars && labels.len() == values.len();
        let last = labels.len().saturating_sub(1);
        for (index, label) in labels.iter().enumerate() {
            if !(last - index).is_multiple_of(every) {
                continue;
            }
            let w = measure(label, t.small);
            let middle = if in_slots {
                r.x + r.w * (index as f32 + 0.5) / labels.len() as f32
            } else {
                r.x + r.w * index as f32 / last.max(1) as f32
            };
            let x = (middle - w / 2.).clamp(r.x, (r.right() - w).max(r.x));
            self.canvas.label_cut(rect(x, r.y, w + 1., r.h), label, t.small, t.dim, 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(values: &[f64]) -> Chart<'_> {
        Chart { has_bars: true, values, labels: &[], max: None, limit: None }
    }

    #[test]
    fn the_highest_value_reaches_the_top() {
        assert_eq!(chart(&[1., 4., 2.]).shares(10), [0.25, 1., 0.5]);
        let with_limit = Chart { limit: Some(8.), ..chart(&[2., 4.]) };
        assert_eq!(with_limit.shares(10), [0.25, 0.5]);
        let with_max = Chart { max: Some(2.), ..chart(&[1., 4.]) };
        assert_eq!(with_max.shares(10), [0.5, 1.]);
    }

    #[test]
    fn values_below_zero_have_room_below_it() {
        let both = chart(&[3., -1., 0.]);
        assert_eq!(both.shares(10), [1., 0., 0.25]);
        assert_eq!((both.share(0.), both.share(9.)), (0.25, 1.));
        assert_eq!(chart(&[-1., -2.]).shares(10), [0.5, 0.]);
        // The one that is furthest from zero stays.
        assert_eq!(chart(&[1., -3., 3., 1.]).shares(2), [0., 1.]);
    }

    #[test]
    fn many_values_become_few_and_keep_their_peaks() {
        let mut values = vec![1.; 10_000];
        values[7] = 100.;
        let shares = chart(&values).shares(100);
        assert_eq!((shares.len(), shares[0]), (100, 1.));
    }

    #[test]
    fn what_is_no_number_counts_as_nothing() {
        let odd = [f64::NAN, f64::INFINITY, 0.];
        assert_eq!(chart(&odd).shares(10), [0.; 3]);
        assert!(chart(&[]).shares(0).is_empty());
        let odd = Chart { max: Some(f64::NAN), limit: Some(-1.), ..chart(&[5.]) };
        assert_eq!(odd.shares(10), [1.]);
    }
}

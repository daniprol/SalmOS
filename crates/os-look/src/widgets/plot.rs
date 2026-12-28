//! Draws a [`Chart`].

use vello_cpu::kurbo::BezPath;

use super::chart::{SWATCH, label_h};
use super::*;
use crate::text::measure;

/// Between two labels.
const LABEL_SPACE: f32 = 10.;
const MOST_BAR_W: f32 = 44.;
/// The line on the dark screen of a classic theme.
const LIGHT: Rgba = hex(0x00ff00);

impl Ui<'_> {
    /// `pointed` is the bar or the point under the mouse.
    pub fn chart(&mut self, r: Rect, chart: &Chart, pointed: Option<usize>) {
        let t = self.theme;
        let mut plot = chart.plot(t, r);
        let on_screen = t.is_classic() && !chart.has_bars;
        let on_dark = on_screen || t.is_dark();
        for (index, name) in chart.names(t, r).into_iter().enumerate() {
            let color = chart.color(t, index, t.is_dark()).unwrap_or(t.accent);
            let y = (name.y + (name.h - SWATCH) / 2.).round();
            let round = if t.is_classic() { 0. } else { 2. };
            self.canvas.skin(rect(name.x, y, SWATCH, SWATCH), &skin(color, color).round(round));
            self.canvas.label_cut(
                Chart::words_of(name),
                chart.rows[index].label,
                t.small,
                t.dim,
                0.,
            );
        }
        if on_screen {
            plot = self.monitor(plot);
        }
        // The upper edge of the highest line or bar is still inside.
        let room = rect(plot.x, plot.y + 2., plot.w, plot.h - 2.);
        if room.w < 1. || room.h < 1. {
            return;
        }
        let rows = chart.shares(chart.most_in(room.w));
        let zero = chart.share(0.);
        if chart.has_bars {
            if let Some(index) = pointed.filter(|index| *index < chart.count()) {
                let slot = room.w / chart.count() as f32;
                let ground = rect(room.x + slot * index as f32, room.y, slot, room.h);
                self.canvas.rect(ground, t.dim.alpha(14));
            }
            self.bars(room, &rows, zero, chart);
        } else {
            for (index, shares) in rows.iter().enumerate() {
                self.curve(room, shares, zero, chart.color(t, index, on_dark), !chart.has_names());
            }
            if let Some(index) = pointed {
                self.pointed_values(room, chart, index, on_dark);
            }
        }
        if let Some(limit) = chart.limit {
            let y = room.bottom() - room.h * chart.share(limit);
            self.dashes(room, y);
        }
        let below = rect(r.x, r.bottom() - label_h(t), r.w, label_h(t));
        self.chart_labels(below, chart);
    }

    /// A line through all values at one place, with a dot on each of them.
    fn pointed_values(&mut self, r: Rect, chart: &Chart, index: usize, on_dark: bool) {
        let t = self.theme;
        let last = chart.count().saturating_sub(1).max(1);
        let x = (r.x + r.w * index as f32 / last as f32).min(r.right() - 1.).round();
        let ink = if on_dark { WHITE } else { t.text };
        self.canvas.rect(rect(x, r.y, self.canvas.hair(1.), r.h), ink.alpha(35));
        for (number, row) in chart.rows.iter().enumerate() {
            let Some(value) = row.values.get(index) else { continue };
            let y = r.bottom() - r.h * chart.share(*value);
            let color =
                chart.color(t, number, on_dark).unwrap_or(if on_dark { LIGHT } else { t.accent });
            let dot = |size: f32| rect(x - size / 2., y - size / 2., size, size);
            let around = if on_dark { BLACK } else { t.paper() };
            self.canvas.skin(dot(9.), &skin(around, around).round(4.5));
            self.canvas.skin(dot(6.), &skin(color, color).round(3.));
        }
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
    fn curve(&mut self, r: Rect, shares: &[f32], zero: f32, color: Option<Rgba>, is_alone: bool) {
        let t = self.theme;
        let own = color;
        let (color, width, below) = match t.family {
            Family::Win95 | Family::Xp => (LIGHT, 1.25, Fill::None),
            Family::Contrast => (t.accent, 2.5, Fill::None),
            Family::Pop => (t.text, 2.5, t.bar_fill.fill.clone()),
            Family::Manga => (t.text, 2.5, t.bar_fill.fill.clone()),
            _ => (t.accent, 1.75, two(t.accent.alpha(24), t.accent.alpha(3))),
        };
        // Areas on top of each other would hide what is behind them.
        let (color, below) = match own {
            Some(own) if is_alone && !t.is_classic() => (own, own.alpha(16).into()),
            Some(own) => (own, Fill::None),
            None => (color, below),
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

    fn bars(&mut self, r: Rect, rows: &[Vec<f32>], zero: f32, chart: &Chart) {
        let t = self.theme;
        let count = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let slot = r.w / count as f32;
        let several = rows.len().max(1) as f32;
        let w = (slot * if several > 1. { 0.8 } else { 0.68 } / several).floor();
        let w = w.clamp(2., MOST_BAR_W);
        let ground = (r.bottom() - r.h * zero).round();
        for (number, shares) in rows.iter().enumerate() {
            let mut look = self.bar_look(w, chart.color(t, number, t.is_dark()));
            let round = if w < 8. { 0. } else { look.radius[0].min(4.) };
            // A line of the page is between two bars that belong together.
            let gap = if several > 1. && w > 4. && look.border.0 < 1.5 { 1. } else { 0. };
            for (index, share) in shares.iter().enumerate().filter(|(_, share)| **share != zero) {
                let first = r.x + slot * (index as f32 + 0.5) - w * several / 2.;
                let x = (first + w * number as f32).round();
                // Little is still more than nothing.
                let h = (r.h * (share - zero).abs()).round().max(2.);
                let (y, radius) = if *share > zero {
                    (ground - h, [round, round, 0., 0.])
                } else {
                    (ground, [0., 0., round, round])
                };
                look.radius = if w < 6. { look.radius } else { radius };
                self.canvas.skin(rect(x, y, w - gap, h), &look);
            }
        }
        self.zero_line(r, zero);
    }

    /// A bar that is so wide, in this color or in that of its theme.
    fn bar_look(&self, w: f32, color: Option<Rgba>) -> Skin {
        let t = self.theme;
        if w < 6. {
            return skin(color.unwrap_or(t.accent), t.text);
        }
        let mut look = t.bar_fill.clone().flat();
        match (t.family, &look.fill) {
            // Its light is for a lying bar.
            (Family::Xp, Fill::Down(stops)) => look.fill = Fill::Across(stops.clone()),
            (Family::Manga, _) => look.border = (2., t.text.into()),
            _ => {}
        }
        if let Some(color) = color {
            look.fill = color.into();
            if !t.is_bold() {
                look.border.0 = 0.;
            }
        }
        look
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
        let Chart { labels, has_bars, .. } = *chart;
        let t = self.theme;
        let widest = labels.iter().map(|label| measure(label, t.small)).fold(1., f32::max);
        let most = ((r.w + LABEL_SPACE) / (widest + LABEL_SPACE)).floor().max(1.) as usize;
        let every = labels.len().div_ceil(most).max(1);
        // Bars have theirs in the middle. The ends of a line are the ends of its labels.
        let in_slots = has_bars && labels.len() == chart.count();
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

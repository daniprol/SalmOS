//! Antialiased lines, for the marks and icons of Smooth themes.

use os_core::theme::Color;

use super::Canvas;
use super::color::{mix, parts_of_256};
use crate::ui::rect::Rect;

impl Canvas {
    /// Lines of even thickness through lists of points. The points are on a grid whose corner is
    /// at `x`, `y`. The grid and the lines are `size` times as large as usual.
    pub fn strokes(
        &mut self,
        (x, y): (f32, f32),
        lines: &[Vec<(f32, f32)>],
        size: f32,
        width: f32,
        color: Color,
    ) {
        let scale = self.scale as f32;
        let half = width * size * scale / 2.0;
        let clip = self.on_screen(self.clip);
        let segments = lines.iter().flat_map(|line| line.windows(2)).map(|ends| {
            let on_screen =
                |(px, py): (f32, f32)| ((x + px * size) * scale, (y + py * size) * scale);
            (on_screen(ends[0]), on_screen(ends[1]))
        });
        let around = |a: (f32, f32), b: (f32, f32)| {
            let reach = half + 1.0;
            let (left, top) = ((a.0.min(b.0) - reach).floor(), (a.1.min(b.1) - reach).floor());
            let (right, bottom) = ((a.0.max(b.0) + reach).ceil(), (a.1.max(b.1) + reach).ceil());
            Rect::new(left as i32, top as i32, (right - left) as i32, (bottom - top) as i32)
                .intersect(clip)
        };
        let boxes = segments.clone().map(|(a, b)| around(a, b)).filter(|area| area.w * area.h > 0);
        let Some(area) = boxes.reduce(Rect::union) else { return };

        // Where lines meet, the most covered one counts.
        let mut covered = vec![0f32; (area.w * area.h) as usize];
        for (a, b) in segments {
            let (vx, vy) = (b.0 - a.0, b.1 - a.1);
            let length = (vx * vx + vy * vy).max(1e-6);
            let near = around(a, b);
            for py in near.y..near.bottom() {
                for px in near.x..near.right() {
                    let (dx, dy) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                    let share = ((dx * vx + dy * vy) / length).clamp(0.0, 1.0);
                    let distance = (dx - share * vx).hypot(dy - share * vy);
                    let spot = &mut covered[((py - area.y) * area.w + px - area.x) as usize];
                    *spot = spot.max((half + 0.5 - distance).clamp(0.0, 1.0));
                }
            }
        }
        let rows = covered.chunks(area.w as usize);
        for ((_, row), covered) in self.rows(area).zip(rows) {
            for (pixel, covered) in row.iter_mut().zip(covered) {
                *pixel = mix(*pixel, color.0, parts_of_256(*covered));
            }
        }
    }
}

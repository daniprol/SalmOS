//! The marks on what an agent did, over the finished window. What the person should look at has another color and a
//! stronger edge, and in High Contrast a broken one, so that nobody needs to tell the colors apart.

use os_core::MarkKind;
use os_look::canvas::rect;
use os_look::skin::{Fill, Rgba};
use os_look::theme::Family;
use os_look::widgets::Change;

use super::Painter;
use crate::ui::layout::{MarkBox, MarkShape, joined};
use crate::ui::rect::Rect;

/// How much of the color is on the ground, in percent. The letters below have to stay easy to read.
const GROUND: u32 = 10;
const LOOK_AT_GROUND: u32 = 22;
/// The edge of something that needs no look.
const EDGE: u32 = 60;
/// The corner that says that there is a note.
const CORNER: f32 = 7.0;

impl Painter<'_> {
    pub(super) fn marks_in(&mut self, window: &str) {
        let boxes = self.marks.boxes.iter().filter(|mark| mark.window == window);
        for (mark, area) in joined(boxes.clone()) {
            let color = self.color_of(mark);
            match mark.shape {
                MarkShape::Area => self.area(mark, area, color),
                MarkShape::Letters => self.behind_letters(mark, area, color),
                MarkShape::Gap => self.gap(area, color),
                MarkShape::Line => self.ui.canvas.rect(area.into(), color),
            }
        }
        boxes.for_each(|mark| self.old_words(mark, self.color_of(mark)));
    }

    fn color_of(&self, mark: &MarkBox) -> Rgba {
        let theme = self.ui.theme;
        match (&mark.mark.doubt, &mark.mark.kind) {
            (Some(_), _) => theme.warn,
            (None, MarkKind::Gone { .. }) => theme.tones.bad.color,
            (None, MarkKind::Note { .. }) => theme.agent,
            _ => theme.tones.good.color,
        }
    }

    fn is_plain(&self) -> bool {
        self.ui.theme.family == Family::Contrast
    }

    fn round(&self) -> f32 {
        self.ui.theme.button.normal.radius[0].min(4.0)
    }

    fn area(&mut self, mark: &MarkBox, area: Rect, color: Rgba) {
        let radius = self.round();
        let is_doubt = mark.mark.doubt.is_some();
        // The edge is inside, so that it doesn't cross the one of the row beside it.
        if self.is_plain() {
            let place = area.inset(1).into();
            if is_doubt {
                self.ui.canvas.dashed(place, 0.0, 3.0, [8.0, 4.0], color);
            } else {
                self.ui.canvas.ring(place, [0.0; 4], 2.0, &Fill::Solid(color));
            }
        } else {
            let (ground, edge, width) =
                if is_doubt { (LOOK_AT_GROUND, 100, 1.5) } else { (GROUND, EDGE, 1.0) };
            let place = area.into();
            self.ground(area, radius, color.alpha(ground));
            self.ui.canvas.ring(place, [radius; 4], width, &Fill::Solid(color.alpha(edge)));
        }
        if matches!(mark.mark.kind, MarkKind::Note { .. }) {
            let (right, top) = (area.right() as f32, area.y as f32);
            for step in 0..CORNER as i32 {
                let w = CORNER - step as f32;
                self.ui.canvas.rect(rect(right - w, top + step as f32, w, 1.0), color);
            }
        }
    }

    /// Without an edge at the sides: a text can go on in the next line.
    fn behind_letters(&mut self, mark: &MarkBox, area: Rect, color: Rgba) {
        let is_doubt = mark.mark.doubt.is_some();
        if !self.is_plain() {
            let share = if is_doubt { LOOK_AT_GROUND } else { GROUND + 4 };
            self.ground(area, self.round().min(3.0), color.alpha(share));
        }
        let h = if self.is_plain() || is_doubt { 2 } else { 1 };
        let below = Rect { y: area.bottom() - h, h, ..area };
        self.ui.canvas.rect(below.into(), color);
    }

    fn ground(&mut self, area: Rect, radius: f32, color: Rgba) {
        self.ui.canvas.clip(area.into(), [radius; 4]);
        self.ui.canvas.rect(area.into(), color);
        self.ui.canvas.unclip();
    }

    /// A line with a small wedge at its top, like the sign that people put into a text by hand.
    fn gap(&mut self, area: Rect, color: Rgba) {
        self.ui.canvas.rect(area.into(), color);
        for step in 0..3 {
            let out = 3 - step;
            self.ui
                .canvas
                .rect(Rect::new(area.x - out, area.y + step, area.w + out * 2, 1).into(), color);
        }
    }

    /// What is gone, with a line through it.
    fn old_words(&mut self, mark: &MarkBox, color: Rgba) {
        let Some((place, words)) = &mark.old else { return };
        let theme = self.ui.theme;
        if mark.mark.doubt.is_some() && !self.is_plain() {
            self.ground(*place, self.round(), theme.warn.alpha(LOOK_AT_GROUND));
            let edge = Fill::Solid(theme.warn);
            self.ui.canvas.ring((*place).into(), [self.round(); 4], 1.5, &edge);
        } else if !self.is_plain() {
            self.ground(*place, self.round(), theme.change_colors(Change::Removed).0);
        }
        let inside = Rect { x: place.x + 4, w: place.w - 8, ..*place };
        self.ui.canvas.label(inside.into(), words, theme.body, theme.text, 0.0);
        let middle = Rect { y: place.y + place.h / 2, h: 1, ..inside };
        self.ui.canvas.rect(middle.into(), color);
    }
}

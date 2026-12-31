//! The boxes of a slider, and the number for each place on it.

use os_look::Theme;

use crate::ui::rect::{Rect, centered, px};

const GROOVE_H: i32 = 6;

pub fn slider_height(theme: &Theme) -> i32 {
    px(theme.slider_thumb()) + 4
}

/// The numbers as an app wrote them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderRange {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SliderPart {
    /// The line that the thumb slides along.
    pub groove: Rect,
    pub thumb: Rect,
    /// Where the thumb is, from 0 to 1.
    pub share: f32,
    pub value: f64,
    range: SliderRange,
}

impl SliderPart {
    pub fn new(rect: Rect, value: f64, range: SliderRange, theme: &Theme) -> Self {
        let thumb_w = px(theme.slider_thumb());
        let share = ((value - range.min) / (range.max - range.min)) as f32;
        let makes_sense = range.min < range.max && share.is_finite();
        let share = if makes_sense { share.clamp(0.0, 1.0) } else { 0.0 };
        let run = (rect.w - thumb_w).max(0) as f32;
        let thumb_x = rect.x + (run * share).round() as i32;
        let groove_y = rect.y + centered(rect.h, GROOVE_H);
        SliderPart {
            groove: Rect::new(rect.x, groove_y, rect.w, GROOVE_H),
            thumb: Rect::new(thumb_x, rect.y, thumb_w, rect.h),
            share,
            value,
            range,
        }
    }

    /// The value when the middle of the thumb is at `x`.
    pub fn value_at(&self, x: i32) -> f64 {
        let run = f64::from((self.groove.w - self.thumb.w).max(1));
        let share = f64::from(x - self.groove.x - self.thumb.w / 2) / run;
        self.nearest(self.range.min + share.clamp(0.0, 1.0) * (self.range.max - self.range.min))
    }

    /// Some steps further, or back.
    pub fn moved(&self, steps: f64) -> f64 {
        self.nearest(self.value + steps * self.step())
    }

    /// The end where the smallest value is, and the other one.
    pub fn ends(&self) -> (f64, f64) {
        (self.nearest(self.range.min), self.nearest(self.range.max))
    }

    fn step(&self) -> f64 {
        let SliderRange { min, max, step } = self.range;
        if step.is_finite() && step > 0.0 { step } else { (max - min) / 100.0 }
    }

    /// The closest value that is some whole steps after the smallest one. The largest one always
    /// counts. Without a sensible range the value stays as it is.
    pub fn nearest(&self, value: f64) -> f64 {
        let (min, max) = (self.range.min, self.range.max);
        let steps = ((value - min) / self.step()).round();
        let stepped = (min + steps * self.step()).max(min).min(max);
        let nearest = if value >= max { max } else { stepped };
        // 0.1 + 0.2 is 0.30000000000000004, which nobody wants to read.
        let rounded = (nearest * 1e9).round() / 1e9;
        if min < max && rounded.is_finite() { rounded } else { self.value }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 100 pixels for the middle of the thumb, from x = 10 to x = 110.
    fn slider(value: f64, min: f64, max: f64, step: f64) -> SliderPart {
        let range = SliderRange { min, max, step };
        let theme = &os_look::theme::all()[0];
        SliderPart::new(Rect::new(0, 0, 120, 24), value, range, theme)
    }

    #[test]
    fn every_place_has_a_whole_number_of_steps() {
        let tenths = slider(0.3, 0.0, 1.0, 0.1);
        assert_eq!((tenths.thumb.x, tenths.value_at(40)), (30, 0.3), "it stays under the mouse");
        assert_eq!((tenths.value_at(-50), tenths.value_at(500)), (0.0, 1.0));
        assert_eq!((tenths.moved(-1.0), tenths.moved(1.0)), (0.2, 0.4));
        let uneven = slider(-5.0, -5.0, 5.0, 4.0);
        assert_eq!((uneven.value_at(50), uneven.value_at(110)), (-1.0, 5.0));
        assert_eq!((uneven.moved(-1.0), uneven.ends()), (-5.0, (-5.0, 5.0)));
    }

    #[test]
    fn numbers_that_make_no_sense_change_nothing() {
        for (min, max) in [(5.0, 5.0), (9.0, 1.0), (f64::NAN, 1.0)] {
            let slider = slider(3.0, min, max, 1.0);
            assert_eq!((slider.share, slider.value_at(80), slider.moved(1.0)), (0.0, 3.0, 3.0));
        }
        assert_eq!(slider(3.0, 0.0, 10.0, 0.0).moved(1.0), 3.1, "a hundredth is the step then");
    }
}

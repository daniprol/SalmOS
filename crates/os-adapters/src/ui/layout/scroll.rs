//! Scroll bars.

use os_core::Theme;

use crate::ui::rect::Rect;
use crate::ui::themes::is_smooth;

/// A part of the screen that scrolls up and down, with its bar on the right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollArea {
    /// Where the mouse wheel works: the content and the bar.
    pub view: Rect,
    pub bar: Rect,
    /// The square buttons at the ends of the bar, in themes that have them.
    pub arrows: Option<(Rect, Rect)>,
    /// The part of the bar where the thumb moves.
    pub run: Rect,
    pub thumb: Rect,
    /// How many pixels the content is moved up. From 0 to `max`.
    pub offset: i32,
    pub max: i32,
}

impl ScrollArea {
    /// `content_h` pixels of content, of which `visible_h` show at a time.
    pub fn new(
        view: Rect,
        bar: Rect,
        content_h: i32,
        visible_h: i32,
        wanted_offset: i32,
        theme: &Theme,
    ) -> Self {
        let max = (content_h - visible_h).max(0);
        let offset = wanted_offset.clamp(0, max);
        let arrow = if theme.scrollbar.arrows { bar.w.min(bar.h / 2) } else { 0 };
        let run = Rect::new(bar.x, bar.y + arrow, bar.w, bar.h - arrow * 2);
        let share = (visible_h as f32 / content_h.max(1) as f32).clamp(0.0, 1.0);
        // Smooth themes draw it with a margin.
        let min_thumb = if is_smooth(theme) { 16 } else { 8 };
        let thumb_h = ((run.h as f32 * share).round() as i32).max(min_thumb).min(run.h);
        let moved = (run.h - thumb_h) as f32 * offset as f32 / max.max(1) as f32;
        let arrow_at = |y| Rect::new(bar.x, y, bar.w, arrow);
        ScrollArea {
            view,
            bar,
            arrows: (arrow > 0).then(|| (arrow_at(bar.y), arrow_at(bar.bottom() - arrow))),
            run,
            thumb: Rect::new(bar.x, run.y + moved.round() as i32, bar.w, thumb_h),
            offset,
            max,
        }
    }

    /// The bar at the right side of a box, `edge` pixels inside of it.
    pub fn bar_at_edge(field: Rect, edge: i32, theme: &Theme) -> Rect {
        let w = i32::from(theme.scrollbar.w);
        Rect::new(field.right() - edge - w, field.y + edge, w, field.h - edge * 2)
    }

    /// The offset that puts the top of the thumb at `y`, for dragging it.
    pub fn offset_for_thumb(&self, y: i32) -> i32 {
        let room = (self.run.h - self.thumb.h).max(1);
        let moved = (y - self.run.y).clamp(0, room);
        (moved as f32 * self.max as f32 / room as f32).round() as i32
    }
}

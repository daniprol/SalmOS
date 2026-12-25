//! A box on the screen, in logical pixels.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// Negative sizes become 0, so a box that ran out of space is empty instead of inside out.
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w: w.max(0), h: h.max(0) }
    }

    pub fn right(self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    pub fn intersect(self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Rect::new(x, y, self.right().min(other.right()) - x, self.bottom().min(other.bottom()) - y)
    }

    /// The smallest box around both.
    pub fn union(self, other: Rect) -> Rect {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Rect::new(x, y, self.right().max(other.right()) - x, self.bottom().max(other.bottom()) - y)
    }

    /// The same box with `by` pixels taken off every side.
    pub fn inset(self, by: i32) -> Rect {
        Rect::new(self.x + by, self.y + by, self.w - by * 2, self.h - by * 2)
    }
}

impl From<Rect> for os_look::Rect {
    fn from(rect: Rect) -> Self {
        os_look::canvas::rect(rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32)
    }
}

impl From<os_look::Rect> for Rect {
    /// To the closest whole pixels, so that boxes that touch still do.
    fn from(rect: os_look::Rect) -> Self {
        let (x, y) = (px(rect.x), px(rect.y));
        Rect::new(x, y, px(rect.right()) - x, px(rect.bottom()) - y)
    }
}

/// A length of a theme in whole pixels.
pub fn px(length: f32) -> i32 {
    length.round() as i32
}

/// The offset that centers something `inner` pixels long in `outer` pixels.
pub fn centered(outer: i32, inner: i32) -> i32 {
    (outer - inner) >> 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_that_do_not_touch_have_an_empty_overlap() {
        let overlap = Rect::new(0, 0, 10, 10).intersect(Rect::new(20, 0, 5, 5));
        assert_eq!(overlap.w, 0);
        assert!(!overlap.contains(20, 0));
    }

    #[test]
    fn neighbors_share_their_edge() {
        let left = Rect::from(os_look::canvas::rect(0.0, 0.0, 3.3, 1.0));
        let right = Rect::from(os_look::canvas::rect(3.3, 0.0, 2.3, 1.0));
        assert_eq!((left.right(), right.x, right.w), (3, 3, 3));
    }
}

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

/// A box that can start and end between two logical pixels, for the fine lines and shapes of
/// Smooth themes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FineRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<Rect> for FineRect {
    fn from(rect: Rect) -> Self {
        FineRect { x: rect.x as f32, y: rect.y as f32, w: rect.w as f32, h: rect.h as f32 }
    }
}

impl FineRect {
    pub fn inset(self, by: f32) -> FineRect {
        FineRect { x: self.x + by, y: self.y + by, w: self.w - by * 2.0, h: self.h - by * 2.0 }
    }

    /// The box in screen pixels, with `scale` of them per logical pixel.
    pub fn to_pixels(self, scale: i32) -> Rect {
        let place = |at: f32| (at * scale as f32).round() as i32;
        let (x, y) = (place(self.x), place(self.y));
        Rect::new(x, y, place(self.x + self.w) - x, place(self.y + self.h) - y)
    }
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
    fn neighbors_share_their_edge_in_screen_pixels() {
        let left = FineRect { x: 0.0, y: 0.0, w: 3.3, h: 1.0 }.to_pixels(2);
        let right = FineRect { x: 3.3, y: 0.0, w: 2.0, h: 1.0 }.to_pixels(2);
        assert_eq!(left.right(), right.x);
    }
}

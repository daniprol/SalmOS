//! A box in logical pixels.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn inset(&self, by: f32) -> Rect {
        rect(self.x + by, self.y + by, (self.w - by * 2.).max(0.), (self.h - by * 2.).max(0.))
    }
    pub fn grow(&self, by: f32) -> Rect {
        rect(self.x - by, self.y - by, self.w + by * 2., self.h + by * 2.)
    }
    pub fn shift(&self, dx: f32, dy: f32) -> Rect {
        rect(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// A box of this size in the middle.
    pub fn middle(&self, w: f32, h: f32) -> Rect {
        rect((self.x + (self.w - w) / 2.).round(), (self.y + (self.h - h) / 2.).round(), w, h)
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }
}

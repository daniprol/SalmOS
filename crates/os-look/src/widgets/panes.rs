//! The parts of a window that go from edge to edge: the toolbar, the list at the side, the page
//! and the line at the bottom.

use super::*;

/// The room around the rows of a list that has no box of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowsRoom {
    pub side: f32,
    pub above: f32,
    pub row_h: f32,
}

impl Theme {
    /// `at_side` for the list at the side of a window, which leads to what is beside it.
    pub fn rows_room(&self, at_side: bool) -> RowsRoom {
        let room = |side, above, row_h| RowsRoom { side, above, row_h };
        match (self.family, at_side) {
            (Family::Win95, _) => room(4., 4., self.row_h),
            (Family::Xp, true) => room(15., 16., self.tall(22.)),
            (Family::Material, true) => room(0., 8., self.tall(40.)),
            (Family::Mac | Family::Xfce, true) => room(0., 8., self.row_h),
            (Family::Xp | Family::Material | Family::Mac | Family::Xfce, false) => {
                room(0., 0., self.row_h)
            }
            (_, true) => room(8., 8., self.row_h),
            (_, false) => room(4., 4., self.row_h),
        }
    }

    /// The distance between a page and its edges.
    pub fn page_pad(&self) -> f32 {
        self.space(if self.is_classic() { 12. } else { 20. })
    }

    /// The color of a text at the side of a window.
    pub fn side_ink(&self) -> Rgba {
        if self.family == Family::Xp { WHITE } else { self.dim }
    }
}

impl Ui<'_> {
    pub fn toolbar(&mut self, r: Rect) {
        let t = self.theme;
        self.canvas.skin(r, &t.toolbar);
        if t.family == Family::Win95 {
            return self.rule(r.x, r.bottom() - 2., r.w);
        }
        let color = if t.family == Family::Mac { hex(0xb4b4b4) } else { t.line };
        let line = self.canvas.hair(t.line_w());
        self.canvas.rect(rect(r.x, r.bottom() - line, r.w, line), color);
    }

    /// The ground of the list at the side, with the line that ends it. `rows` is how high the
    /// rows are together.
    pub fn side(&mut self, r: Rect) {
        let t = self.theme;
        self.canvas.skin(r, &Skin { fill: t.side.clone(), ..Skin::default() });
        match t.family {
            Family::Win95 => {
                self.canvas.skin(rect(r.x + 2., r.y + 2., r.w - 4., r.h - 4.), &t.list);
            }
            Family::Xp => {}
            _ => self.stand(r.right() - self.canvas.hair(t.line_w()), r.y, r.h),
        }
    }

    /// Windows XP has a light card around the rows at the side.
    pub fn side_card(&mut self, r: Rect, rows_h: f32) {
        if self.is(Family::Xp) && rows_h > 0. {
            let card = rect(r.x + 10., r.y + 10., r.w - 20., (rows_h + 12.).min(r.h - 20.));
            self.canvas.skin(card, &skin(hex(0xd6dff7), BLACK).line(1., WHITE).round(3.));
        }
    }

    pub fn page(&mut self, r: Rect) {
        let t = self.theme;
        self.canvas.skin(r, &Skin { fill: t.view.clone(), ..Skin::default() });
        if t.family == Family::Win95 {
            self.canvas.rect(r, hex(0xc0c0c0));
            self.canvas.skin(r.inset(2.), &t.list);
        }
    }

    /// The ground of the line at the bottom. Returns the room for its text.
    pub fn status(&mut self, r: Rect) {
        if self.is(Family::Win95) {
            self.canvas.skin(rect(r.x + 2., r.y + 2., r.w - 4., r.h - 2.), &self.theme.tray);
        } else {
            self.rule(r.x, r.y, r.w);
        }
    }

    /// The ground of a row. Returns the color for its text.
    pub fn row(&mut self, r: Rect, at_side: bool, on: bool, hover: bool) -> Rgba {
        let t = self.theme;
        let ink = if at_side && t.family == Family::Xp { hex(0x215dc6) } else { t.text };
        if on {
            let s = if self.front { &t.select } else { &t.select_off };
            self.canvas.skin(r, s);
            return s.ink;
        }
        if hover && t.hover.fill != Fill::None {
            self.canvas.skin(r, &t.hover);
        }
        ink
    }

    /// The row with the keyboard. In old Windows it is always marked, elsewhere among several that are
    /// selected.
    pub fn row_mark(&mut self, r: Rect, on: bool) {
        let t = self.theme;
        let look = if self.front { &t.select } else { &t.select_off };
        let ink = if on { look.ink } else { t.text };
        if t.is_classic() {
            return self.dotted(r, ink.alpha(80));
        }
        // Some themes have a line around chosen rows already.
        let inside = 1. + t.select.border.0;
        let radius = (t.select.radius[0] - inside).max(0.);
        self.canvas.ring(r.inset(inside), [radius; 4], 1., &Fill::Solid(ink.alpha(45)));
    }

    /// Between two rows of a table.
    pub fn row_line(&mut self, r: Rect, index: usize) {
        let t = self.theme;
        match t.family {
            Family::Mac if index % 2 == 1 => self.canvas.rect(r, hex(0xf4f6fa)),
            Family::Shadcn | Family::Material => {
                let line = self.canvas.hair(1.);
                self.canvas.rect(rect(r.x, r.bottom() - line, r.w, line), t.line);
            }
            _ => {}
        }
    }
}

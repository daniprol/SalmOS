//! The grounds of a comparison: green for what is new, red for what goes away.

use super::*;

const GREEN: Rgba = hex(0x2da44e);
const RED: Rgba = hex(0xe5484d);

/// What a line of a comparison is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    /// There is nothing on this side.
    Nothing,
}

impl Theme {
    /// The color of the paper behind texts.
    pub fn paper(&self) -> Rgba {
        let color = |fill: &Fill| match fill {
            Fill::Solid(color) if color.3 > 200 => Some(*color),
            Fill::Dots { paper, .. } | Fill::Lines { paper, .. } => Some(*paper),
            _ => None,
        };
        color(&self.view).or(color(&self.list.fill)).unwrap_or(WHITE)
    }

    /// The ground of a line, and the stronger one of the letters in it that changed.
    pub fn change_colors(&self, change: Change) -> (Rgba, Rgba) {
        let paper = self.paper();
        let is_dark = contrast(paper, WHITE) > contrast(paper, BLACK);
        let (ground, strong) = if is_dark { (0.3, 0.6) } else { (0.14, 0.36) };
        match change {
            Change::Added => (paper.mix(GREEN, ground), paper.mix(GREEN, strong)),
            Change::Removed => (paper.mix(RED, ground), paper.mix(RED, strong)),
            Change::Nothing => (paper.mix(self.dim, 0.1), paper),
        }
    }

    /// The ground of the lines between the parts of a comparison.
    pub fn quiet_ground(&self) -> Rgba {
        self.paper().mix(self.dim, 0.12)
    }
}

impl Ui<'_> {
    /// Behind a photo or a page of a document.
    pub fn around_picture(&mut self, r: Rect) {
        // The paper of this theme has an edge that looks pressed in.
        let edge = if self.theme.family == Family::Win95 { 2. } else { 0. };
        let r = rect(r.x + edge, r.y + edge, r.w - edge * 2., r.h - edge * 2.);
        self.canvas.rect(r, self.theme.quiet_ground());
    }

    /// A line just outside of a photo.
    pub fn picture_edge(&mut self, r: Rect) {
        self.canvas.rect(rect(r.x - 1., r.y - 1., r.w + 2., r.h + 2.), self.theme.line);
    }

    /// The name of a file above its changes.
    pub fn diff_file(&mut self, r: Rect, path: &str) {
        let t = self.theme;
        self.canvas.rect(r, t.quiet_ground());
        let line = self.canvas.hair(t.line_w());
        self.canvas.rect(rect(r.x, r.bottom() - line, r.w, line), t.line);
        let size = t.small_icon();
        let icon = rect(r.x + 10., r.y, size, r.h).middle(size, size);
        picture(self.canvas, t, "document", icon.x, icon.y, size);
        let text = rect(icon.right() + 8., r.y, r.w - size - 28., r.h);
        self.canvas.label_cut(text, path, t.strong, t.text, 0.);
    }
}

//! What shows an agent at work: the sign of a step, what a person said, the mode, and the ground
//! of a question.

use std::f64::consts::TAU;

use vello_cpu::kurbo::{Arc, BezPath};

use super::*;

/// How many positions the turning sign has.
pub const TURNS: u8 = 8;

/// What is going on with a step, an agent or an app that is being made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Waiting,
    /// Goes around, with a position below `TURNS`.
    Working(u8),
    Paused,
    /// A person has to answer first.
    Asking,
    Done,
    Stopped,
    Failed,
}

impl Theme {
    /// The ground of what the person said, opposite the agent's words.
    pub fn said(&self) -> Skin {
        let plain = |look: &Skin| Skin { shadows: Vec::new(), ..look.clone() };
        match self.family {
            Family::Shadcn => plain(&self.primary.normal).corners([12., 12., 3., 12.]),
            Family::Upstream => plain(&self.primary.normal).corners([15., 15., 4., 15.]),
            Family::Material => plain(&self.primary.normal).corners([16., 16., 4., 16.]),
            Family::Mac => plain(&self.select).round(11.),
            Family::Breeze | Family::Xfce => plain(&self.select).round(6.),
            Family::Xp => plain(&self.select).round(4.),
            Family::Win95 => plain(&self.select),
            Family::Pop => plain(&self.chip).corners([10., 10., 2., 10.]),
            Family::Manga => plain(&self.menu_on).corners([12., 12., 0., 12.]),
            Family::Contrast => plain(&self.chip),
        }
    }

    /// The ground of a question that waits in a conversation.
    pub fn question(&self) -> Skin {
        let strong = match &self.fix.fill {
            Fill::Solid(color) => *color,
            Fill::Down(colors) => colors.last().map_or(self.warn, |(_, color)| *color),
            _ => self.warn,
        };
        let (paper, ink) = match self.family {
            Family::Contrast => (BLACK, WHITE),
            Family::Win95 => (hex(0xffffe1), BLACK),
            Family::Shadcn => (strong.mix(WHITE, 0.55), self.text),
            _ => (strong.mix(WHITE, 0.86), self.text),
        };
        let edge = match self.family {
            Family::Shadcn => self.fix.border.1.clone(),
            Family::Pop | Family::Manga | Family::Win95 => self.text.into(),
            _ => strong.into(),
        };
        let radius = self.agent_box.radius[0].min(10.);
        skin(paper, ink).round(radius).line(self.line_w(), edge)
    }

    /// The label of a mode with its icon, and an arrow that opens the choice.
    pub fn mode_w(&self, label: &str) -> f32 {
        (crate::text::measure(label, self.small) + 36. + self.icon_size(14.)).ceil()
    }
}

impl Ui<'_> {
    /// `ink` is the color of the text beside it.
    pub fn stage(&mut self, r: Rect, stage: Stage, ink: Rgba) {
        let quiet = ink.alpha(55);
        match stage {
            Stage::Waiting => self.circle(r, 0., TAU, quiet),
            Stage::Working(at) => self.turning(r, at % TURNS, ink),
            Stage::Paused => self.icon("pause", r, quiet),
            Stage::Asking => self.icon("circle-help", r, ink),
            Stage::Done => self.icon("check", r, ink),
            Stage::Stopped => self.icon("minus", r, quiet),
            Stage::Failed => self.icon("triangle-alert", r, ink),
        }
    }

    fn turning(&mut self, r: Rect, at: u8, ink: Rgba) {
        let from = TAU * f64::from(at) / f64::from(TURNS);
        if self.theme.is_classic() || self.is(Family::Mac) {
            return self.spokes(r, at, ink);
        }
        self.circle(r, 0., TAU, ink.alpha(20));
        self.circle(r, from, TAU * 0.3, ink);
    }

    /// Part of a circle, from an angle on, clockwise.
    fn circle(&mut self, r: Rect, from: f64, sweep: f64, ink: Rgba) {
        let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
        let arc = Arc::new((0., 0.), (1., 1.), from, sweep, 0.);
        self.canvas.stroke(
            &arc.to_path(0.01),
            cx,
            cy,
            6. * self.theme.sizes.icons,
            self.theme.stroke.min(2.2),
            ink,
        );
    }

    /// Eight lines around a middle. The one at `at` is the strongest, and those before it fade.
    fn spokes(&mut self, r: Rect, at: u8, ink: Rgba) {
        let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
        for spoke in 0..TURNS {
            let (sin, cos) = (TAU * f64::from(spoke) / f64::from(TURNS)).sin_cos();
            let mut line = BezPath::new();
            line.move_to((cos * 3., sin * 3.));
            line.line_to((cos * 6., sin * 6.));
            let age = (at + TURNS - spoke) % TURNS;
            self.canvas.stroke(
                &line,
                cx,
                cy,
                self.theme.sizes.icons,
                1.6,
                ink.alpha(100 - u32::from(age) * 11),
            );
        }
    }

    /// The strip below the title of a window that the person must know something about. `label_w` is
    /// what its buttons leave of the width.
    pub fn window_sign(&mut self, r: Rect, picture: &str, label: &str, label_w: f32) {
        let t = self.theme;
        let (paper, ink) = match t.family {
            Family::Contrast => (BLACK, WHITE),
            Family::Win95 => (hex(0xffffe1), BLACK),
            Family::Shadcn => (t.agent.mix(WHITE, 0.95), t.text),
            _ => (t.agent.mix(WHITE, 0.9), t.text),
        };
        let line = t.line_w();
        self.canvas.skin(r, &skin(paper, ink));
        let edge = if t.is_classic() || t.family == Family::Contrast { ink } else { t.line };
        self.canvas.skin(rect(r.x, r.bottom() - line, r.w, line), &skin(edge, ink));
        let size = t.icon_size(14.);
        let y = (r.y + (r.h - size) / 2.).round();
        let sign = if t.family == Family::Contrast { ink } else { t.agent };
        line_icon(self.canvas, t, picture, r.x + 10., y, size, sign);
        self.canvas.label_cut(
            rect(r.x + 17. + size, r.y, label_w - 25. - size, r.h - line),
            label,
            t.small,
            ink,
            0.,
        );
    }

    /// A dot at the corner of a picture: the agent did something there.
    pub fn news(&mut self, picture: Rect) {
        let size = (picture.w * 0.25).max(8.);
        let dot = rect(picture.right() - size * 0.6, picture.y - size * 0.4, size, size);
        let edge = if self.is(Family::Contrast) { BLACK } else { WHITE };
        // The agent's own color would not stand out from the pictures there.
        let ink = if self.is(Family::Shadcn) { hex(0x2563eb) } else { self.theme.agent };
        self.canvas.skin(dot, &skin(ink, WHITE).round(size / 2.).line(1., edge));
    }

    /// The mode of a conversation. `is_loud` for the one that asks no questions.
    pub fn mode(&mut self, r: Rect, label: &str, is_loud: bool, is_open: bool) {
        let t = self.theme;
        let look = if is_loud { &t.fix } else { &t.chip };
        self.canvas.skin(r, look);
        let icon = if is_loud { "triangle-alert" } else { "lock" };
        let size = t.icon_size(14.);
        let y = (r.y + (r.h - size) / 2.).round();
        line_icon(self.canvas, t, icon, r.x + 7., y, size, look.ink);
        self.canvas.label_cut(
            rect(r.x + 13. + size, r.y, r.w - 33. - size, r.h),
            label,
            t.small,
            look.ink,
            0.,
        );
        let turn = if is_open { "chevron-up" } else { "chevron-down" };
        line_icon(
            self.canvas,
            t,
            turn,
            r.right() - 19.,
            (r.y + (r.h - 12.) / 2.).round(),
            12.,
            look.ink,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_person_said_can_be_read_in_every_theme() {
        for theme in crate::theme::all() {
            let said = theme.said();
            assert_ne!(said.fill, Fill::None, "{}", theme.id);
            assert_ne!(said.fill, Fill::Solid(said.ink), "{}", theme.id);
        }
    }
}

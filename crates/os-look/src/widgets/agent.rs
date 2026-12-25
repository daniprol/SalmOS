//! What shows an agent at work: the sign of a step, what a person said, the mode, and the ground
//! of a question.

use std::f64::consts::TAU;

use vello_cpu::kurbo::{Arc, BezPath};

use super::*;

/// The width and height of a sign.
pub const STAGE_ICON: f32 = 16.;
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

    /// The label of a mode with its icon, and an arrow that opens the choice.
    pub fn mode_w(&self, label: &str) -> f32 {
        (crate::text::measure(label, self.small) + 50.).ceil()
    }
}

impl Ui<'_> {
    /// `ink` is the color of the text beside it.
    pub fn stage(&mut self, r: Rect, stage: Stage, ink: Rgba) {
        let quiet = ink.a(55);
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
        if self.t.is_classic() || self.is(Family::Mac) {
            return self.spokes(r, at, ink);
        }
        self.circle(r, 0., TAU, ink.a(20));
        self.circle(r, from, TAU * 0.3, ink);
    }

    /// Part of a circle, from an angle on, clockwise.
    fn circle(&mut self, r: Rect, from: f64, sweep: f64, ink: Rgba) {
        let (cx, cy) = (r.x + r.w / 2., r.y + r.h / 2.);
        let arc = Arc::new((0., 0.), (1., 1.), from, sweep, 0.);
        self.c.stroke(&arc.to_path(0.01), cx, cy, 6., self.t.stroke.min(2.2), ink);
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
            self.c.stroke(&line, cx, cy, 1., 1.6, ink.a(100 - u32::from(age) * 11));
        }
    }

    /// The strip below the title of a window that only tries something out.
    pub fn trial(&mut self, r: Rect, label: &str) {
        let t = self.t;
        let (paper, ink) = match t.family {
            Family::Contrast => (BLACK, WHITE),
            Family::Win95 => (hex(0xffffe1), BLACK),
            Family::Shadcn => (t.agent.mix(WHITE, 0.95), t.text),
            _ => (t.agent.mix(WHITE, 0.9), t.text),
        };
        let line = t.line_w();
        self.c.skin(r, &skin(paper, ink));
        let edge = if t.is_classic() || t.family == Family::Contrast { ink } else { t.line };
        self.c.skin(rect(r.x, r.bottom() - line, r.w, line), &skin(edge, ink));
        let y = (r.y + (r.h - 14.) / 2.).round();
        let sign = if t.family == Family::Contrast { ink } else { t.agent };
        line_icon(self.c, t, "flask-conical", r.x + 10., y, 14., sign);
        self.c.label_cut(rect(r.x + 31., r.y, r.w - 39., r.h - line), label, t.small, ink, 0.);
    }

    /// The mode of a conversation. `is_loud` for the one that asks no questions.
    pub fn mode(&mut self, r: Rect, label: &str, is_loud: bool, is_open: bool) {
        let t = self.t;
        let look = if is_loud { &t.fix } else { &t.chip };
        self.c.skin(r, look);
        let icon = if is_loud { "triangle-alert" } else { "lock" };
        let y = (r.y + (r.h - 14.) / 2.).round();
        line_icon(self.c, t, icon, r.x + 7., y, 14., look.ink);
        self.c.label_cut(rect(r.x + 27., r.y, r.w - 47., r.h), label, t.small, look.ink, 0.);
        let turn = if is_open { "chevron-up" } else { "chevron-down" };
        line_icon(self.c, t, turn, r.right() - 19., y + 1., 12., look.ink);
    }

    /// The ground of a question that waits in a conversation. Returns the color for its text.
    pub fn question(&mut self, r: Rect) -> Rgba {
        let t = self.t;
        let strong = match &t.fix.fill {
            Fill::Solid(color) => *color,
            Fill::Down(colors) => colors.last().map_or(t.warn, |(_, color)| *color),
            _ => t.warn,
        };
        let (paper, ink) = match t.family {
            Family::Contrast => (BLACK, WHITE),
            Family::Win95 => (hex(0xffffe1), BLACK),
            Family::Shadcn => (strong.mix(WHITE, 0.55), t.text),
            _ => (strong.mix(WHITE, 0.86), t.text),
        };
        let radius = t.agent_box.radius[0].min(10.);
        let edge = match t.family {
            Family::Shadcn => t.fix.border.1.clone(),
            Family::Pop | Family::Manga | Family::Win95 => t.text.into(),
            _ => strong.into(),
        };
        self.c.skin(r, &skin(paper, ink).round(radius).line(t.line_w(), edge));
        ink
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

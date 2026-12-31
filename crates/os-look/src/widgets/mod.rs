//! How each widget looks. A painter gets a box, a theme and a state, and nothing else.

mod agent;
mod badge;
mod bar;
mod buttons;
mod calendar;
mod cargo;
mod chart;
mod chat;
mod code;
mod desk;
mod diff;
mod dock;
mod feed;
mod fields;
mod marks;
mod panels;
mod panes;
mod plot;
mod preview;
mod sizes;
mod switcher;
mod tabs;
mod tones;
mod window;

pub use agent::{Stage, TURNS};
pub use badge::badge_w;
pub use bar::{BarBoxes, Task, bar_boxes};
pub use calendar::DayLook;
pub use cargo::cargo_size;
pub use chart::{Chart, ChartRow};
pub use code::Token;
pub use diff::Change;
pub use dock::dock_boxes;
pub use panels::MenuRow;
pub use panes::RowsRoom;
pub use preview::preview;
pub use sizes::MENU_RULE;
pub use switcher::switcher_boxes;
pub use tabs::{tab_boxes, tab_cross};
pub use window::{Act, Title, WindowBoxes, title_label, title_mark, window_boxes};

use vello_cpu::kurbo::{Circle, Shape};

use crate::canvas::*;
use crate::icons::{
    glyph, is_picture, logo_mark, mark, pebble_is_too_large, picture, small_salmon,
    tool as line_icon,
};
use crate::skin::*;
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Primary,
    Ghost,
    Fix,
    Plain,
    Accent,
}

/// A canvas and a theme: what every painter needs.
pub struct Ui<'a> {
    pub canvas: &'a mut Canvas,
    pub theme: &'a Theme,
    /// Whether the window being drawn is in front.
    pub front: bool,
}

impl Ui<'_> {
    pub fn is(&self, family: Family) -> bool {
        self.theme.family == family
    }

    pub(super) fn dot(&mut self, cx: f32, cy: f32, r: f32, fill: &Fill) {
        self.canvas.path(&Circle::new((0., 0.), 1.).to_path(0.002), cx, cy, r, fill)
    }

    /// Shows which widget has the keyboard.
    pub fn focus(&mut self, r: Rect, radius: f32) {
        match self.theme.focus {
            Focus::Dotted => {
                let q = r.inset(if self.is(Family::Win95) { 4. } else { 3. });
                self.dotted(q, self.theme.text.alpha(70));
            }
            Focus::Ring { gap, width, color } => {
                let g = r.grow(gap + width);
                self.canvas.ring(g, [radius + gap + width; 4], width, &Fill::Solid(color))
            }
        }
    }

    /// Every second pixel of a line around `q`.
    fn dotted(&mut self, q: Rect, k: Rgba) {
        let l = 1.;
        let mut x = q.x;
        while x < q.right() {
            self.canvas.rect(rect(x, q.y, l, l), k);
            self.canvas.rect(rect(x, q.bottom() - l, l, l), k);
            x += 2.
        }
        let mut y = q.y;
        while y < q.bottom() {
            self.canvas.rect(rect(q.x, y, l, l), k);
            self.canvas.rect(rect(q.right() - l, y, l, l), k);
            y += 2.
        }
    }

    pub fn icon(&mut self, name: &str, r: Rect, color: Rgba) {
        let s = self.theme.icon;
        let q = r.middle(s, s);
        line_icon(self.canvas, self.theme, name, q.x, q.y, s, color)
    }

    /// The sign of an app in one colour.
    pub fn sign(&mut self, app: &str, x: f32, y: f32, size: f32, ink: Rgba, back: Rgba) {
        if app == "salmos" {
            logo_mark(self.canvas, x, y, size, ink, back)
        } else if app == "salmon" {
            match self.theme.icons {
                Icons::Pebble => small_salmon(self.canvas, x, y, size, ink, back),
                _ => mark(self.canvas, x, y - 1., size + 2., ink, back),
            }
        } else {
            let name = if is_picture(app) { glyph(app) } else { app };
            line_icon(self.canvas, self.theme, name, x, y, size, ink)
        }
    }

    /// A small picture. On a ground with a color of its own, lines have the color of the text there.
    pub fn small_picture(&mut self, name: &str, x: f32, y: f32, size: f32, on: Option<&Skin>) {
        let lines = match self.theme.icons {
            Icons::Contrast | Icons::Line => true,
            // There is no room for a pebble around them.
            Icons::Pebble => pebble_is_too_large(self.theme, size),
            _ => false,
        };
        match on {
            Some(look) if lines || !is_picture(name) => {
                self.sign(name, x, y, size, look.ink, bar::behind(&look.fill));
            }
            _ => picture(self.canvas, self.theme, name, x, y, size),
        }
    }
}

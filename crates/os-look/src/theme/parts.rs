//! What a theme can choose from: the states of a box, and the kinds of bars, tabs and pictures.

use serde::{Deserialize, Serialize};

use crate::skin::*;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct States {
    pub normal: Skin,
    pub hover: Option<Skin>,
    pub down: Option<Skin>,
    pub off: Option<Skin>,
    pub on: Option<Skin>,
}
impl States {
    pub fn new(normal: Skin) -> Self {
        States { normal, ..Default::default() }
    }
    pub fn hover(mut self, s: Skin) -> Self {
        self.hover = Some(s);
        self
    }
    pub fn down(mut self, s: Skin) -> Self {
        self.down = Some(s);
        self
    }
    pub fn off(mut self, s: Skin) -> Self {
        self.off = Some(s);
        self
    }
    pub fn on(mut self, s: Skin) -> Self {
        self.on = Some(s);
        self
    }
    pub fn get(&self, s: State) -> &Skin {
        let it = match s {
            State::Normal => None,
            State::Hover => self.hover.as_ref(),
            State::Down => self.down.as_ref().or(self.on.as_ref()),
            State::Off => self.off.as_ref(),
            State::On => self.on.as_ref().or(self.down.as_ref()),
        };
        it.unwrap_or(&self.normal)
    }
}
#[derive(Debug, Clone, Copy, Eq, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Normal,
    Hover,
    Down,
    Off,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Focus {
    Ring { gap: f32, width: f32, color: Rgba },
    Dotted,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Caption {
    /// Three round lights on the left.
    Lights,
    /// Line glyphs on the right.
    Glyphs,
}
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tabs {
    Sheet,
    Segmented,
    Underline,
}
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Icons {
    Pebble,
    Pixel,
    Gloss,
    Soft,
    Flat,
    Squircle,
    Tonal,
    Line,
    Inked,
    Manga,
    Contrast,
}
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bar {
    /// From edge to edge, at the top.
    Top,
    /// From edge to edge.
    Full,
    /// A panel with air around it.
    Floating,
    /// A menu bar at the top and a dock at the bottom.
    Dock,
}
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wall {
    River,
    Plain,
    Meadow,
    Ridges,
    Facets,
    Sheets,
    Grid,
    Dots,
    Speed,
    Waves,
    Black,
}

/// Whose habits a theme follows: where its lines go, how its marks look, how things are spaced.
/// Colours, fonts and sizes are free.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Upstream,
    Mac,
    Shadcn,
    Material,
    Breeze,
    Xfce,
    Xp,
    Win95,
    Pop,
    Manga,
    Contrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Terminal {
    pub back: Rgba,
    pub text: Rgba,
    pub prompt: Rgba,
    pub error: Rgba,
    pub dim: Rgba,
    /// The colors that programs ask for by number, from black to bright white.
    pub ansi: [Rgba; 16],
}

/// The colors of something that is good or bad.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ToneLook {
    /// For texts, charts and bars. A text gets it as dark or as light as its page needs.
    pub color: Rgba,
    /// A label: its ground, its words, and the line around it.
    pub ground: Rgba,
    pub ink: Rgba,
    pub line: Rgba,
}

impl ToneLook {
    /// With a line around its labels.
    pub const fn lined(self, line: Rgba) -> Self {
        ToneLook { line, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tones {
    pub good: ToneLook,
    pub warning: ToneLook,
    pub bad: ToneLook,
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tool_that_is_switched_on_looks_different_in_every_theme() {
        for theme in crate::theme::all() {
            assert_ne!(theme.tool.get(super::State::On), &theme.tool.normal, "{}", theme.id);
        }
    }
}

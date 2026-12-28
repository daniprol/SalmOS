//! What a box looks like, as data: a small CSS for the widgets.

use serde::{Deserialize, Serialize};

/// Red, green, blue, and how solid it is. In a file it is written like `#e4e4e7` or `#e4e4e780`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

pub const CLEAR: Rgba = Rgba(0, 0, 0, 0);
pub const WHITE: Rgba = hex(0xffffff);
pub const BLACK: Rgba = hex(0);

pub const fn hex(v: u32) -> Rgba {
    Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}
impl Rgba {
    /// The same colour, let through by this many percent.
    pub const fn alpha(self, percent: u32) -> Rgba {
        Rgba(self.0, self.1, self.2, (percent * 255 / 100) as u8)
    }
    pub fn mix(self, o: Rgba, t: f32) -> Rgba {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2), m(self.3, o.3))
    }
}

impl From<Rgba> for String {
    fn from(Rgba(red, green, blue, solid): Rgba) -> String {
        format!("#{red:02x}{green:02x}{blue:02x}{solid:02x}")
    }
}

impl TryFrom<String> for Rgba {
    type Error = String;

    fn try_from(text: String) -> Result<Rgba, String> {
        let digits = text.strip_prefix('#').unwrap_or_default();
        match (digits.len(), u32::from_str_radix(digits, 16)) {
            (6, Ok(value)) => Ok(hex(value)),
            (8, Ok(value)) => {
                let Rgba(red, green, blue, _) = hex(value >> 8);
                Ok(Rgba(red, green, blue, value as u8))
            }
            _ => Err(format!("{text} is not a color like #ff8060")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    #[default]
    None,
    Solid(Rgba),
    /// A gradient from top to bottom.
    Down(Vec<(f32, Rgba)>),
    Across(Vec<(f32, Rgba)>),
    Diagonal(Vec<(f32, Rgba)>),
    /// Screentone.
    Dots {
        paper: Rgba,
        ink: Rgba,
        step: f32,
        size: f32,
    },
    /// Horizontal lines.
    Lines {
        paper: Rgba,
        ink: Rgba,
        step: f32,
        width: f32,
    },
}
impl Fill {
    pub fn is_opaque(&self) -> bool {
        match self {
            Fill::None => false,
            Fill::Solid(c) => c.3 == 255,
            Fill::Down(l) | Fill::Across(l) | Fill::Diagonal(l) => l.iter().all(|s| s.1.3 == 255),
            Fill::Dots { paper, .. } | Fill::Lines { paper, .. } => paper.3 == 255,
        }
    }
}
impl From<Rgba> for Fill {
    fn from(c: Rgba) -> Fill {
        Fill::Solid(c)
    }
}
pub fn down(list: &[(f32, Rgba)]) -> Fill {
    Fill::Down(list.to_vec())
}
pub fn two(a: Rgba, b: Rgba) -> Fill {
    Fill::Down(vec![(0., a), (1., b)])
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
    #[serde(default)]
    pub inset: bool,
}
pub const fn drop(y: f32, blur: f32, spread: f32, color: Rgba) -> Shadow {
    Shadow { x: 0., y, blur, spread, color, inset: false }
}
pub const fn inner(y: f32, blur: f32, color: Rgba) -> Shadow {
    Shadow { x: 0., y, blur, spread: 0., color, inset: true }
}
pub const fn block(x: f32, y: f32, color: Rgba) -> Shadow {
    Shadow { x, y, blur: 0., spread: 0., color, inset: false }
}

/// One-pixel lines, `at` pixels from the edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub at: f32,
    pub top_left: Rgba,
    pub bottom_right: Rgba,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Skin {
    pub fill: Fill,
    pub radius: [f32; 4],
    pub border: (f32, Fill),
    pub edges: Vec<Edge>,
    pub shadows: Vec<Shadow>,
    /// Light on the upper part: its share of the height, and its colours.
    pub gloss: Option<(f32, Vec<(f32, Rgba)>)>,
    pub ink: Rgba,
}
pub fn skin(fill: impl Into<Fill>, ink: Rgba) -> Skin {
    Skin { fill: fill.into(), ink, ..Default::default() }
}
impl Skin {
    pub fn round(mut self, r: f32) -> Self {
        self.radius = [r; 4];
        self
    }
    pub fn corners(mut self, r: [f32; 4]) -> Self {
        self.radius = r;
        self
    }
    pub fn line(mut self, w: f32, f: impl Into<Fill>) -> Self {
        self.border = (w, f.into());
        self
    }
    pub fn edge(mut self, at: f32, tl: Rgba, br: Rgba) -> Self {
        self.edges.push(Edge { at, top_left: tl, bottom_right: br });
        self
    }
    pub fn shade(mut self, s: Shadow) -> Self {
        self.shadows.push(s);
        self
    }
    pub fn flat(mut self) -> Self {
        self.shadows.clear();
        self
    }
    pub fn gloss(mut self, h: f32, a: Rgba, b: Rgba) -> Self {
        self.gloss = Some((h, vec![(0., a), (1., b)]));
        self
    }
    pub fn fill(mut self, f: impl Into<Fill>) -> Self {
        self.fill = f.into();
        self
    }
    pub fn ink(mut self, c: Rgba) -> Self {
        self.ink = c;
        self
    }
}

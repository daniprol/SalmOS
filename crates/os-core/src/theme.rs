//! How a desktop looks. A theme is plain data: the built-in ones are in
//! `os-adapters/src/ui/assets/themes.json`, and people can add their own as JSON files.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub id: String,
    pub name: String,
    /// How corners, letters and icons are rendered.
    pub look: Look,
    pub colors: Colors,

    /// Text, lists, tables and inputs.
    pub body_font: Font,
    /// Buttons, menus, tabs and labels.
    pub control_font: Font,
    pub title_font: Font,
    /// Height of one line of text.
    pub line_h: u8,

    /// How one raised or sunken box is drawn.
    pub bevel: Bevel,
    /// Outline thickness when `bevel` is flat.
    pub line: u8,
    /// Rounded corners on controls.
    pub radius: u8,

    pub frame: Frame,
    /// Window frame thickness.
    pub border: u8,
    pub window_radius: u8,
    /// Offset of the hard drop shadow. 0 for none.
    pub shadow: u8,
    pub soft_shadow: SoftShadow,
    /// Opacity of windows and menus over the wallpaper, in percent. 100 is solid.
    pub glass: u8,
    /// White added at the top of raised controls, in percent, fading to none at the bottom.
    pub sheen: u8,
    pub title: TitleBar,

    /// How the main button of a dialog stands out.
    pub primary: Primary,
    /// The mark in a checked checkbox.
    pub check: Glyph,
    pub wallpaper: Wallpaper,
    pub scrollbar: ScrollBar,
    #[serde(default)]
    pub bar: BarPlace,
    #[serde(default)]
    pub terminal: TerminalColors,

    // Sizes in pixels
    pub control_h: u8,
    pub row_h: u8,
    pub pad: u8,
    pub gap: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Font {
    // Pixel faces
    Thin,
    Strong,
    Chunky,
    Cell,
    // Outline faces
    Sans,
    SansBold,
    SansMono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Look {
    /// Hard pixels, like the machines of the 80s and 90s.
    Pixel,
    /// Antialiased corners and outline fonts.
    Smooth,
}

/// The edge of the screen that the taskbar is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BarPlace {
    Top,
    #[default]
    Bottom,
}

/// A terminal is dark in every theme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerminalColors {
    pub bg: Color,
    pub text: Color,
    pub prompt: Color,
    pub error: Color,
    pub dim: Color,
}

impl Default for TerminalColors {
    fn default() -> Self {
        TerminalColors {
            bg: Color(0x15171c),
            text: Color(0xe6e6e6),
            prompt: Color(0x7ee0b8),
            error: Color(0xff8a80),
            dim: Color(0x9aa0aa),
        }
    }
}

/// A blurred shadow in `colors.dark`. `opacity` is in percent, 0 for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftShadow {
    pub blur: u8,
    pub y: u8,
    pub opacity: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub kind: WallpaperKind,
    pub colors: Vec<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperKind {
    /// The first color.
    Solid,
    /// A checkerboard of two colors.
    Dither,
    /// From the first color at the top to the second at the bottom.
    Gradient,
    /// The first color with soft clouds of the others.
    Mesh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bevel {
    Flat,
    Thick,
    Boxed,
    Drop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    Line,
    Raised,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Primary {
    Outline,
    Ring,
    Fill,
}

/// The small marks used on title buttons, checkboxes and arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Glyph {
    Blank,
    Cross,
    Tick,
    Dash,
    Low,
    Square,
    Nested,
    Shade,
    Dot,
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TitleBar {
    pub h: u8,
    pub fill: TitleFill,
    pub center: bool,
    /// BeOS style: only as wide as the title, sitting above the frame.
    pub tab: bool,
    pub buttons: TitleButtons,
    pub left: Vec<(WindowAction, Glyph)>,
    pub right: Vec<(WindowAction, Glyph)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleFill {
    Solid,
    Stripes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleButtons {
    Raised,
    Outline,
    Plain,
    /// Colored circles.
    Dots,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowAction {
    Close,
    Minimize,
    Zoom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScrollBar {
    pub w: u8,
    pub dither: bool,
    pub arrows: bool,
}

/// 0x00RRGGBB, written as `"#rrggbb"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Color(pub u32);

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6)
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(Color)
            .ok_or_else(|| format!("`{text}` is not a color like #1a2b3c"))
    }
}

impl From<Color> for String {
    fn from(color: Color) -> Self {
        format!("#{:06x}", color.0)
    }
}

/// Every color a theme decides, by the job it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Colors {
    pub desktop: Color,
    pub desktop_text: Color,
    /// Window and dialog background.
    pub face: Color,
    pub text: Color,
    pub dim: Color,
    /// Inputs, lists and tables.
    pub field: Color,
    pub field_text: Color,
    pub button: Color,
    pub button_text: Color,
    pub menu: Color,
    pub menu_text: Color,
    pub select: Color,
    pub select_text: Color,
    pub title: Color,
    pub title_text: Color,
    /// The second color of a striped title bar.
    pub title_alt: Color,
    /// Title bars of windows without the keyboard.
    pub title_off: Color,
    pub title_off_text: Color,
    pub frame: Color,
    // The four edges of a bevel, lightest to darkest
    pub hilite: Color,
    pub light: Color,
    pub shadow: Color,
    pub dark: Color,
    /// Anything that comes from the agent.
    pub agent: Color,
    pub agent_text: Color,
    pub warn: Color,
    pub warn_text: Color,
    pub icon_ink: Color,
    pub icon_paper: Color,
    pub icon_fill: Color,
}

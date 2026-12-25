//! How SalmOS looks. Everything that has colours, lines or letters is here; what an app shows and
//! where a widget goes is not.
//!
//! - [`theme`]: the themes, as plain data.
//! - [`skin`]: the look of one box: its fill, border, corners and shadows.
//! - [`canvas`]: draws shapes and text on the CPU, with `vello_cpu`.
//! - [`text`]: the fonts, and how wide a text is.
//! - [`icons`]: pictures of apps and files, in the style of each theme.
//! - [`wall`]: the wallpapers.
//! - [`widgets`]: one small painter per widget.

pub mod canvas;
pub mod icons;
pub mod skin;
pub mod text;
pub mod theme;
pub mod wall;
pub mod widgets;

mod lucide;
mod pixels;

pub use canvas::{Canvas, Rect};
pub use theme::Theme;
pub use widgets::Ui;

//! From widget tree to pixels, without a display.
//!
//! ```text
//! Desktop ──► layout ──► ScreenLayout ──► draw ──► Canvas (window, PNG)
//!                             ├─────────► hit      (what is under the mouse?)
//!                             └─────────► ascii    (for agents and tests)
//! ```
//!
//! Drawing and the mouse use the same boxes, so what you see is what you click. One drawer
//! serves every theme: it reads values from [`os_core::Theme`] and never asks which theme it is.

pub mod agent_box;
pub mod canvas;
pub mod draw;
pub mod events;
pub mod font;
pub mod headless;
pub mod hit;
pub mod icons;
pub mod layout;
pub mod rect;
pub mod themes;
pub mod view_state;

mod ascii;
mod outline;
#[cfg(test)]
mod tests;

pub use canvas::Canvas;
pub use draw::{paint, paint_layout};
pub use headless::HeadlessRenderer;
pub use hit::{Hit, hit, hover, scroll_at, widget_at};
pub use layout::{ScreenLayout, layout_desktop, work_area};
pub use rect::Rect;
pub use themes::Themes;
pub use view_state::{ViewState, WidgetKey};
